use crate::inference::AnalysisResult;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use solana_sdk::pubkey::Pubkey;
use std::{collections::HashMap, fs, path::PathBuf};
use tempfile::NamedTempFile;
use tracing::{info, warn};

#[derive(Serialize, Deserialize)]
pub(super) struct PendingReveal {
    pub result: AnalysisResult,
    pub salt: [u8; 16],
    pub commit_deadline: i64,
    pub deadline: i64,
    pub model_id: String,
    pub model_pubkey: Pubkey,
}

pub(super) struct RevealStore {
    dir: PathBuf,
    entries: HashMap<Pubkey, PendingReveal>,
}

impl RevealStore {
    pub fn open(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        let mut entries = HashMap::new();
        for file in fs::read_dir(&dir)? {
            let file = file?;
            let name = file.file_name();
            if let Some(id) = name.to_str().and_then(|s| s.strip_suffix(".json")) {
                entries.insert(
                    id.parse()?,
                    serde_json::from_slice(&fs::read(file.path())?)?,
                );
            }
        }
        Ok(Self { dir, entries })
    }

    pub fn save(&mut self, id: Pubkey, pending: PendingReveal) -> Result<()> {
        // Publish a complete, owner-only record without replacing an earlier salt.
        let file = NamedTempFile::new_in(&self.dir)?;
        serde_json::to_writer(file.as_file(), &pending)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(self.dir.join(format!("{id}.json")))?;
        self.entries.insert(id, pending);
        #[cfg(unix)]
        fs::File::open(&self.dir)?.sync_all()?;
        Ok(())
    }

    pub fn contains(&self, id: &Pubkey) -> bool {
        self.entries.contains_key(id)
    }

    pub async fn process_due(
        &mut self,
        now: i64,
        submit: impl AsyncFn(&Pubkey, &PendingReveal) -> Result<()>,
    ) -> Result<()> {
        let mut completed = Vec::new();
        for (id, pending) in &self.entries {
            if now >= pending.deadline {
                warn!("Reveal window closed for {id}");
            } else if now < pending.commit_deadline {
                continue;
            } else if let Err(e) = submit(id, pending).await {
                warn!("Reveal failed for {id}: {e}");
                continue;
            } else {
                info!("Successfully revealed result for {id}");
            }
            completed.push(*id);
        }
        for id in completed {
            fs::remove_file(self.dir.join(format!("{id}.json")))?;
            self.entries.remove(&id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{commit_reveal::CommitReveal, inference::Verdict};

    #[tokio::test]
    async fn restart_preserves_original_commitment_until_removed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let open = || RevealStore::open(dir.path().to_owned());
        let id = Pubkey::new_unique();
        let worker = Pubkey::new_unique();
        let model = Pubkey::new_unique();
        let record = |salt| PendingReveal {
            result: AnalysisResult {
                verdict: Verdict::Manipulated,
                confidence: 91,
                detections: vec![],
                detections_hash: [7; 32],
                processing_time_ms: 10,
            },
            salt,
            commit_deadline: 100,
            deadline: 200,
            model_id: "test".into(),
            model_pubkey: model,
        };
        let pending = record([1; 16]);
        let hash = CommitReveal::compute_commitment(&pending.result, &pending.salt, &worker, &id);
        open()?.save(id, pending)?;
        assert!(open()?.save(id, record([2; 16])).is_err());
        let mut restarted = open()?;
        restarted
            .process_due(99, async |_, _| panic!("too early"))
            .await?;
        restarted
            .process_due(100, async |_, _| anyhow::bail!("RPC unavailable"))
            .await?;
        assert!(open()?.contains(&id));
        open()?
            .process_due(101, async |request, saved| {
                assert_eq!(request, &id);
                assert!(CommitReveal::verify_commitment(
                    &saved.result,
                    &saved.salt,
                    &worker,
                    request,
                    &hash
                ));
                assert_eq!(saved.model_pubkey, model);
                assert_eq!(saved.model_id, "test");
                assert_eq!((saved.commit_deadline, saved.deadline), (100, 200));
                Ok(())
            })
            .await?;
        assert!(open()?.entries.is_empty());

        open()?.save(id, record([3; 16]))?;
        open()?
            .process_due(200, async |_, _| panic!("too late"))
            .await?;
        assert!(open()?.entries.is_empty());
        Ok(())
    }
}
