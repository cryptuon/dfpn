//! Task management for the worker

use anyhow::Result;
use solana_sdk::pubkey::Pubkey;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;
use tokio::time::sleep;
use tokio::time::{interval, timeout};
use tracing::{error, info, warn};

use crate::client::{AvailableTask, DfpnClient};
use crate::commit_reveal::CommitReveal;
use crate::config::Config;
use crate::inference::{create_detector, AnalysisResult, Detector};

/// Maximum retry attempts for RPC operations
const MAX_RETRIES: u32 = 3;

/// Base delay for exponential backoff (in milliseconds)
const BASE_RETRY_DELAY_MS: u64 = 1000;

/// Pending reveal data
struct PendingReveal {
    result: AnalysisResult,
    salt: [u8; 16],
    commit_deadline: i64,
    deadline: i64,
    model_pubkey: Pubkey,
    retry_count: u32,
}

#[async_trait::async_trait]
trait TaskClient: Send + Sync {
    fn pubkey(&self) -> Pubkey;
    async fn now(&self) -> Result<i64>;
    async fn poll(&self, limit: usize) -> Result<Vec<AvailableTask>>;
    async fn commit(&self, request: &Pubkey, commitment: [u8; 32]) -> Result<()>;
    async fn reveal(&self, request: &Pubkey, pending: &PendingReveal) -> Result<()>;
}

#[async_trait::async_trait]
impl TaskClient for DfpnClient {
    fn pubkey(&self) -> Pubkey {
        self.pubkey()
    }
    async fn now(&self) -> Result<i64> {
        self.get_timestamp().await
    }
    async fn poll(&self, limit: usize) -> Result<Vec<AvailableTask>> {
        self.get_available_tasks(limit).await
    }
    async fn commit(&self, request: &Pubkey, commitment: [u8; 32]) -> Result<()> {
        self.submit_commit(request, commitment).await?;
        Ok(())
    }
    async fn reveal(&self, request: &Pubkey, pending: &PendingReveal) -> Result<()> {
        self.submit_reveal(
            request,
            pending.result.verdict as u8,
            pending.result.confidence,
            pending.result.detections_hash,
            pending.salt,
            &pending.model_pubkey,
        )
        .await?;
        Ok(())
    }
}

/// Task manager handles polling, execution, and submission
pub struct TaskManager {
    config: Config,
    client: Arc<dyn TaskClient>,
    detectors: HashMap<String, Arc<dyn Detector>>,
    model_pubkeys: HashMap<String, Pubkey>,
}

impl TaskManager {
    /// Create a new task manager
    pub fn new(config: Config, client: DfpnClient) -> Self {
        Self {
            config,
            client: Arc::new(client),
            detectors: HashMap::new(),
            model_pubkeys: HashMap::new(),
        }
    }

    /// Initialize detectors and model pubkeys from configuration
    fn init_detectors(&mut self) -> Result<()> {
        for model_config in &self.config.models {
            // Create detector
            let detector = create_detector(&self.config, &model_config.id)?;
            self.detectors
                .insert(model_config.id.clone(), detector.into());

            // Parse model pubkey from config (if available)
            if let Some(ref pubkey_str) = model_config.on_chain_id {
                if let Ok(pubkey) = pubkey_str.parse::<Pubkey>() {
                    self.model_pubkeys.insert(model_config.id.clone(), pubkey);
                }
            }
        }
        Ok(())
    }

    /// Get model pubkey for a given model ID
    fn get_model_pubkey(&self, model_id: &str) -> Pubkey {
        self.model_pubkeys
            .get(model_id)
            .copied()
            .unwrap_or_default()
    }

    pub async fn run(mut self) -> Result<()> {
        self.init_detectors()?;
        self.sweep_media().await?;
        Arc::new(self).run_loop().await
    }

    async fn run_loop(self: Arc<Self>) -> Result<()> {
        let limit = self.config.worker.max_concurrent;
        let mut polls = interval(Duration::from_millis(
            self.config.worker.poll_interval_ms.max(1),
        ));
        let mut reveals = interval(Duration::from_secs(1));
        polls.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        reveals.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut polling = JoinSet::<Result<Vec<AvailableTask>>>::new();
        // The bounded set owns each task until we collect its commitment.
        let mut jobs = JoinSet::new();
        let mut active = HashMap::new();
        let mut pending = HashMap::new();

        loop {
            tokio::select! {
                _ = reveals.tick(), if !pending.is_empty() => {
                    if let Err(e) = self.process_pending_reveals(&mut pending).await {
                        warn!("Failed to process reveals: {e}");
                    }
                }
                _ = polls.tick(), if polling.is_empty() && jobs.len() < limit => {
                    let client = self.client.clone();
                    // Allow for already assigned requests in the indexer's first page.
                    let count = limit + pending.len();
                    polling.spawn(async move { client.poll(count).await });
                }
                Some(result) = polling.join_next(), if !polling.is_empty() => {
                    let tasks = match result? {
                        Ok(tasks) => tasks,
                        Err(e) => {
                            warn!("Failed to poll tasks: {e}");
                            continue;
                        }
                    };
                    for task in tasks {
                        if jobs.len() >= limit { break; }
                        let Ok(id) = task.request_id.parse::<Pubkey>() else {
                            warn!("Invalid request ID {}", task.request_id);
                            continue;
                        };
                        if pending.contains_key(&id) || active.values().any(|v| v == &id) {
                            continue;
                        }
                        let worker = self.clone();
                        let handle = jobs.spawn(async move { worker.process_task(id, task).await });
                        active.insert(handle.id(), id);
                    }
                }
                Some(result) = jobs.join_next_with_id(), if !jobs.is_empty() => {
                    match result {
                        Ok((job, result)) => {
                            let id = active.remove(&job).unwrap();
                            match result {
                                Ok(reveal) => { pending.insert(id, reveal); }
                                Err(e) => error!("Failed to process task {id}: {e}"),
                            }
                        }
                        Err(e) => {
                            active.remove(&e.id());
                            error!("Task failed: {e}");
                        }
                    }
                }
            }
        }
    }

    async fn process_task(
        &self,
        request_pubkey: Pubkey,
        task: AvailableTask,
    ) -> Result<PendingReveal> {
        info!("Processing task: {}", task.request_id);

        anyhow::ensure!(
            self.client.now().await? < task.commit_deadline,
            "Commit window closed"
        );
        let model_id = self.select_model(task.modalities)?;
        let model_pubkey = self.get_model_pubkey(&model_id);
        let detector = self
            .detectors
            .get(&model_id)
            .ok_or_else(|| anyhow::anyhow!("Model {} not found", model_id))?;

        // Cancel download or inference on timeout, never an in-flight commit.
        let result = timeout(
            Duration::from_secs(self.config.worker.task_timeout),
            async {
                let (media, hash) =
                    retry_async(|| self.fetch_media(&task), MAX_RETRIES, "fetch_media").await?;
                anyhow::ensure!(
                    hash == task.content_hash_bytes(),
                    "Content hash mismatch: expected {}, got {}",
                    task.content_hash,
                    hex_encode(&hash)
                );
                detector.analyze(media.path()).await
            },
        )
        .await??;

        info!(
            "Inference complete for {}: verdict={:?}, confidence={}",
            task.request_id, result.verdict, result.confidence
        );

        let salt = CommitReveal::generate_salt();
        let commitment = CommitReveal::compute_commitment(
            &result,
            &salt,
            &self.client.pubkey(),
            &request_pubkey,
        );

        retry_async(
            || async {
                anyhow::ensure!(
                    self.client.now().await? < task.commit_deadline,
                    "Commit window closed"
                );
                self.client.commit(&request_pubkey, commitment).await
            },
            MAX_RETRIES,
            "submit_commit",
        )
        .await?;

        info!("Commit submitted for task {}", task.request_id);

        Ok(PendingReveal {
            result,
            salt,
            commit_deadline: task.commit_deadline,
            deadline: task.deadline,
            model_pubkey,
            retry_count: 0,
        })
    }

    async fn process_pending_reveals(
        &self,
        pending: &mut HashMap<Pubkey, PendingReveal>,
    ) -> Result<()> {
        let now = self.client.now().await?;
        pending.retain(|id, reveal| {
            if now >= reveal.deadline {
                warn!("Reveal window closed for {id}");
                return false;
            }
            true
        });
        // Submit the whole due batch before waiting for confirmations.
        let due = pending.iter_mut().filter(|(_, r)| now >= r.commit_deadline);
        let results = futures_util::future::join_all(due.map(|(id, reveal)| async move {
            if let Err(e) = self.client.reveal(id, reveal).await {
                reveal.retry_count += 1;
                warn!("Reveal failed for {id}: {e}");
                if reveal.retry_count < MAX_RETRIES {
                    return None;
                }
            }
            Some(*id)
        }))
        .await;
        for id in results.into_iter().flatten() {
            pending.remove(&id);
        }
        Ok(())
    }

    async fn sweep_media(&self) -> Result<()> {
        let dir = &self.config.storage.temp_dir;
        tokio::fs::create_dir_all(dir).await?;
        let mut files = tokio::fs::read_dir(dir).await?;
        let age = Duration::from_secs(self.config.storage.cleanup_after_seconds);
        while let Some(file) = files.next_entry().await? {
            let path = file.path();
            if path.extension().is_some_and(|ext| ext == "media")
                && file.file_type().await?.is_file()
            {
                let modified = file.metadata().await?.modified()?;
                if modified.elapsed().is_ok_and(|elapsed| elapsed >= age) {
                    tokio::fs::remove_file(path).await?;
                }
            }
        }
        Ok(())
    }

    async fn fetch_media(
        &self,
        task: &AvailableTask,
    ) -> Result<(tempfile::NamedTempFile, [u8; 32])> {
        // Download media
        let response = reqwest::get(&task.storage_uri).await?;

        if !response.status().is_success() {
            anyhow::bail!("Failed to fetch media: HTTP {}", response.status());
        }

        let bytes = response.bytes().await?;

        // Check file size
        let size_mb = bytes.len() as u64 / (1024 * 1024);
        if size_mb > self.config.storage.max_file_size_mb {
            anyhow::bail!(
                "File size {} MB exceeds maximum {} MB",
                size_mb,
                self.config.storage.max_file_size_mb
            );
        }

        let dir = self.config.storage.temp_dir.clone();
        tokio::task::spawn_blocking(move || {
            use sha2::{Digest, Sha256};
            use std::io::Write;
            let mut file = tempfile::Builder::new().suffix(".media").tempfile_in(dir)?;
            file.write_all(&bytes)?;
            Ok((file, Sha256::digest(&bytes).into()))
        })
        .await?
    }

    /// Select appropriate model for given modalities
    fn select_model(&self, modalities: u8) -> Result<String> {
        for model_config in &self.config.models {
            let model_modalities = parse_modality_bits(&model_config.modalities);
            if model_modalities & modalities != 0 {
                return Ok(model_config.id.clone());
            }
        }

        anyhow::bail!("No model found for modalities {}", modalities)
    }
}

/// Retry an async operation with exponential backoff
async fn retry_async<F, Fut, T>(operation: F, max_retries: u32, operation_name: &str) -> Result<T>
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let mut last_error = None;

    for attempt in 0..max_retries {
        match operation().await {
            Ok(result) => return Ok(result),
            Err(e) => {
                let delay = BASE_RETRY_DELAY_MS * 2u64.pow(attempt);
                warn!(
                    "{} failed (attempt {}/{}): {}. Retrying in {}ms",
                    operation_name,
                    attempt + 1,
                    max_retries,
                    e,
                    delay
                );
                last_error = Some(e);
                sleep(Duration::from_millis(delay)).await;
            }
        }
    }

    Err(last_error.unwrap_or_else(|| {
        anyhow::anyhow!("{} failed after {} retries", operation_name, max_retries)
    }))
}

/// Encode bytes as hex string
fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Parse modality strings to bits
fn parse_modality_bits(modalities: &[String]) -> u8 {
    let mut bits: u8 = 0;
    for modality in modalities {
        match modality.to_lowercase().as_str() {
            "image" | "image_authenticity" => bits |= 1 << 0,
            "video" | "video_authenticity" => bits |= 1 << 1,
            "audio" | "audio_authenticity" => bits |= 1 << 2,
            "face" | "face_manipulation" => bits |= 1 << 3,
            "voice" | "voice_cloning" => bits |= 1 << 4,
            "generated" | "generated_content" => bits |= 1 << 5,
            _ => {}
        }
    }
    bits
}

#[cfg(test)]
mod tests;
