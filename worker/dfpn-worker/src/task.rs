//! Task management for the worker

use anyhow::Result;
use solana_sdk::pubkey::Pubkey;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio::time::sleep;
use tokio::time::{interval, timeout};
use tracing::{debug, error, info, warn};

use crate::client::{AvailableTask, DfpnClient};
use crate::commit_reveal::CommitReveal;
use crate::config::Config;
use crate::inference::{create_detector, Detector};
use crate::monitoring::Monitoring;

/// Maximum retry attempts for RPC operations
const MAX_RETRIES: u32 = 3;

/// Base delay for exponential backoff (in milliseconds)
const BASE_RETRY_DELAY_MS: u64 = 1000;

mod media;
mod reveals;
use reveals::{PendingReveal, RevealStore};

#[async_trait::async_trait]
trait TaskClient: Send + Sync {
    fn pubkey(&self) -> Pubkey;
    async fn now(&self) -> Result<i64>;
    async fn poll(&self, limit: usize) -> Result<Vec<AvailableTask>>;
    async fn commit(&self, request: &Pubkey, commitment: [u8; 32]) -> Result<()>;
    async fn reveal(&self, request: &Pubkey, pending: &PendingReveal) -> Result<()>;
    /// Download media with the size, scheme and address limits in `media`.
    async fn fetch_media(
        &self,
        uri: &str,
        storage: &crate::config::StorageConfig,
        timeout: Duration,
    ) -> Result<tempfile::TempPath> {
        media::download(uri, storage, timeout).await
    }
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
    /// Commitments saved before submission, so a restart can still reveal them.
    pending_reveals: Mutex<RevealStore>,
    monitoring: Arc<Monitoring>,
}

impl TaskManager {
    /// Create a new task manager
    pub fn new(config: Config, client: DfpnClient, monitoring: Arc<Monitoring>) -> Result<Self> {
        let state_dir =
            std::path::PathBuf::from(shellexpand::tilde(&config.storage.state_dir).as_ref())
                .join(format!("{:?}", config.network))
                .join(client.pubkey().to_string());
        let pending_reveals = Mutex::new(RevealStore::open(state_dir)?);
        Ok(Self {
            config,
            client: Arc::new(client),
            detectors: HashMap::new(),
            model_pubkeys: HashMap::new(),
            pending_reveals,
            monitoring,
        })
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
        self.monitoring
            .models_loaded
            .set(self.detectors.len() as i64);
        self.monitoring
            .pending_reveals
            .set(self.pending_reveals.lock().await.len() as i64);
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

        loop {
            tokio::select! {
                _ = reveals.tick() => {
                    if let Err(e) = self.process_pending_reveals().await {
                        warn!("Failed to process reveals: {e}");
                    }
                }
                _ = polls.tick(), if polling.is_empty() && jobs.len() < limit => {
                    let client = self.client.clone();
                    // Allow for already assigned requests in the indexer's first page.
                    let count = limit + self.pending_reveals.lock().await.len();
                    polling.spawn(async move { client.poll(count).await });
                }
                Some(result) = polling.join_next(), if !polling.is_empty() => {
                    let tasks = match result? {
                        Ok(tasks) => {
                            self.monitoring.poll_succeeded();
                            tasks
                        }
                        Err(e) => {
                            warn!("Failed to poll tasks: {e}");
                            continue;
                        }
                    };
                    let pending = self.pending_reveals.lock().await;
                    for task in tasks {
                        if jobs.len() >= limit { break; }
                        let Ok(id) = task.request_id.parse::<Pubkey>() else {
                            warn!("Invalid request ID {}", task.request_id);
                            continue;
                        };
                        if pending.contains(&id) || active.values().any(|v| v == &id) {
                            continue;
                        }
                        let worker = self.clone();
                        self.monitoring.tasks_in_progress.inc();
                        let handle = jobs.spawn(async move { worker.process_task(id, task).await });
                        active.insert(handle.id(), id);
                    }
                }
                Some(result) = jobs.join_next_with_id(), if !jobs.is_empty() => {
                    match result {
                        Ok((job, result)) => {
                            self.monitoring.tasks_in_progress.dec();
                            let id = active.remove(&job).unwrap();
                            if let Err(e) = result {
                                self.monitoring.failed.inc();
                                error!("Failed to process task {id}: {e}");
                            }
                        }
                        Err(e) => {
                            self.monitoring.tasks_in_progress.dec();
                            self.monitoring.failed.inc();
                            active.remove(&e.id());
                            error!("Task failed: {e}");
                        }
                    }
                }
            }
        }
    }

    async fn process_task(&self, request_pubkey: Pubkey, task: AvailableTask) -> Result<()> {
        info!("Processing task: {}", task.request_id);

        if self.client.now().await? >= task.commit_deadline {
            warn!(
                "Task {} commit deadline has passed, skipping",
                task.request_id
            );
            self.monitoring.skipped.inc();
            return Ok(());
        }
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
                // Dropping the path on any error or timeout removes the file.
                let media = self
                    .client
                    .fetch_media(
                        &task.storage_uri,
                        &self.config.storage,
                        Duration::from_secs(self.config.worker.task_timeout),
                    )
                    .await?;
                let (media, expected) = (Arc::new(media), task.content_hash_bytes());
                let path = media.clone();
                tokio::task::spawn_blocking(move || verify_content_hash(&path, &expected))
                    .await??;
                let timer = self
                    .monitoring
                    .inference
                    .with_label_values(&[&model_id])
                    .start_timer();
                let result = detector.analyze(&media).await;
                timer.observe_duration();
                result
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

        // Persist before sending. A failed RPC may still have landed on chain.
        let mut store = self.pending_reveals.lock().await;
        store.save(
            request_pubkey,
            PendingReveal {
                result,
                salt,
                commit_deadline: task.commit_deadline,
                deadline: task.deadline,
                model_id,
                model_pubkey,
            },
        )?;
        self.monitoring.pending_reveals.set(store.len() as i64);
        drop(store);

        retry_async(
            || async {
                anyhow::ensure!(
                    self.client.now().await? < task.commit_deadline,
                    "Commit window closed"
                );
                self.client
                    .commit(&request_pubkey, commitment)
                    .await
                    .inspect_err(|_| self.monitoring.commit_failures.inc())
            },
            MAX_RETRIES,
            "submit_commit",
        )
        .await?;

        info!("Commit submitted for task {}", task.request_id);
        self.monitoring.committed.inc();

        Ok(())
    }

    /// Retry due reveals on each tick until they succeed or the window closes.
    async fn process_pending_reveals(&self) -> Result<()> {
        if self.pending_reveals.lock().await.is_empty() {
            return Ok(());
        }
        let now = self.client.now().await?;
        // Don't hold the store while reveals confirm, so commits can still be saved.
        let due = {
            let mut store = self.pending_reveals.lock().await;
            let before = store.len();
            let due = store.take_due(now)?;
            // Records past the reveal deadline were dropped unrevealed.
            self.monitoring.failed.inc_by((before - store.len()) as u64);
            due
        };
        // Submit the whole due batch before waiting for confirmations.
        let results = futures_util::future::join_all(due.iter().map(|(id, reveal)| async move {
            match self.client.reveal(id, reveal).await {
                Ok(()) => {
                    self.monitoring.revealed.inc();
                    info!("Successfully revealed result for {id}");
                    Some(*id)
                }
                Err(e) => {
                    self.monitoring.reveal_failures.inc();
                    warn!("Reveal failed for {id}: {e}");
                    None
                }
            }
        }))
        .await;
        let mut store = self.pending_reveals.lock().await;
        for id in results.into_iter().flatten() {
            store.remove(&id)?;
        }
        self.monitoring.pending_reveals.set(store.len() as i64);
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

/// Verify that the downloaded file matches the requested content hash
fn verify_content_hash(path: &std::path::Path, expected_hash: &[u8; 32]) -> Result<()> {
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    let mut file = std::fs::File::open(path)?;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let computed_hash: [u8; 32] = hasher.finalize().into();

    anyhow::ensure!(
        &computed_hash == expected_hash,
        "Content hash mismatch: expected {}, got {}",
        hex_encode(expected_hash),
        hex_encode(&computed_hash)
    );
    debug!("Content hash verified: {}", hex_encode(expected_hash));
    Ok(())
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
