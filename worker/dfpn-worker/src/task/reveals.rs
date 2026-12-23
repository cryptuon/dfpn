use crate::inference::AnalysisResult;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use solana_sdk::pubkey::Pubkey;
use std::{collections::HashMap, fs, path::PathBuf};
use tempfile::NamedTempFile;
use tracing::warn;

#[derive(Clone, Serialize, Deserialize)]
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

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Drop records whose reveal window has closed and return copies of those
    /// whose commit window has closed, ready to reveal.
    pub fn take_due(&mut self, now: i64) -> Result<Vec<(Pubkey, PendingReveal)>> {
        let expired: Vec<Pubkey> = self
            .entries
            .iter()
            .filter(|(_, pending)| now >= pending.deadline)
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            warn!("Reveal window closed for {id}");
            self.remove(&id)?;
        }
        Ok(self
            .entries
            .iter()
            .filter(|(_, pending)| now >= pending.commit_deadline)
            .map(|(id, pending)| (*id, pending.clone()))
            .collect())
    }

    /// Forget a record once it is revealed or can no longer be revealed.
    pub fn remove(&mut self, id: &Pubkey) -> Result<()> {
        if self.entries.remove(id).is_some() {
            fs::remove_file(self.dir.join(format!("{id}.json")))?;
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
        assert!(open()?.take_due(99)?.is_empty());
        // Taking due records leaves them on disk until a reveal succeeds.
        assert_eq!(open()?.take_due(100)?.len(), 1);
        assert!(open()?.contains(&id));
        let mut restarted = open()?;
        let due = restarted.take_due(101)?;
        assert_eq!(due.len(), 1);
        let (request, saved) = due[0].clone();
        assert_eq!(request, id);
        assert!(CommitReveal::verify_commitment(
            &saved.result,
            &saved.salt,
            &worker,
            &request,
            &hash
        ));
        assert_eq!(saved.model_pubkey, model);
        assert_eq!(saved.model_id, "test");
        assert_eq!((saved.commit_deadline, saved.deadline), (100, 200));
        restarted.remove(&request)?;
        assert!(open()?.is_empty());

        open()?.save(id, record([3; 16]))?;
        assert!(open()?.take_due(200)?.is_empty());
        assert!(open()?.is_empty());
        Ok(())
    }
}
