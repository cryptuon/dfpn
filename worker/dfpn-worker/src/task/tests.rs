use super::*;
use crate::config::ModelConfig;
use crate::inference::{AnalysisResult, DummyDetector};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering::SeqCst};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Notify;

#[derive(Default)]
struct FakeClient {
    tasks: Vec<AvailableTask>,
    clock: AtomicI64,
    requests: std::sync::Mutex<std::collections::HashSet<Pubkey>>,
    reveals: AtomicUsize,
    finished: Notify,
    revealed: Notify,
}

#[async_trait::async_trait]
impl TaskClient for FakeClient {
    fn pubkey(&self) -> Pubkey {
        Pubkey::default()
    }
    async fn now(&self) -> Result<i64> {
        Ok(self.clock.load(SeqCst))
    }
    async fn poll(&self, _: usize) -> Result<Vec<AvailableTask>> {
        let mut tasks = self.tasks.clone();
        tasks.insert(0, tasks[0].clone());
        Ok(tasks)
    }
    async fn commit(&self, request: &Pubkey, _: [u8; 32]) -> Result<()> {
        self.requests.lock().unwrap().insert(*request);
        self.finished.notify_one();
        Ok(())
    }
    async fn reveal(&self, _: &Pubkey, _: &PendingReveal) -> Result<()> {
        self.reveals.fetch_add(1, SeqCst);
        self.revealed.notify_one();
        Ok(())
    }
    // The fixture serves plain HTTP on loopback, which `media::download` rejects,
    // so fetch directly and keep the bounded write.
    async fn fetch_media(
        &self,
        uri: &str,
        storage: &crate::config::StorageConfig,
        _: Duration,
    ) -> Result<tempfile::TempPath> {
        media::save_response(reqwest::get(uri).await?, storage).await
    }
}

#[derive(Default)]
struct SlowDetector {
    stall_after_first: bool,
    calls: AtomicUsize,
    stalled: Notify,
}

#[async_trait::async_trait]
impl Detector for SlowDetector {
    async fn analyze(&self, path: &Path) -> Result<AnalysisResult> {
        assert!(path.is_file());
        let call = self.calls.fetch_add(1, SeqCst);
        if self.stall_after_first {
            if call > 0 {
                self.stalled.notify_one();
                return std::future::pending().await;
            }
        } else {
            sleep(Duration::from_secs(2)).await;
        }
        DummyDetector::new("test".into(), vec![])
            .analyze(path)
            .await
    }
    fn supported_modalities(&self) -> Vec<String> {
        vec!["image".into()]
    }
    fn model_id(&self) -> &str {
        "test"
    }
}

async fn fixture() -> (TaskManager, Arc<FakeClient>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap().keep();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0; 1024];
            let _ = socket.read(&mut buf).await.unwrap();
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nmedia",
                )
                .await
                .unwrap();
        }
    });
    let tasks = (0..4)
        .map(|_| AvailableTask {
            request_id: Pubkey::new_unique().to_string(),
            content_hash: hex_encode(&Sha256::digest(b"media")),
            storage_uri: uri.clone(),
            modalities: 1,
            fee_amount: 0,
            commit_deadline: 10,
            deadline: 20,
        })
        .collect();
    let client = Arc::new(FakeClient {
        tasks,
        ..Default::default()
    });
    let mut config = Config::default();
    config.worker.max_concurrent = 4;
    config.worker.poll_interval_ms = 60_000;
    config.storage.temp_dir = dir.path().to_string_lossy().into_owned();
    config.models.push(ModelConfig {
        id: "test".into(),
        modalities: vec!["image".into()],
        gpu_required: false,
        path: String::new(),
        runtime: String::new(),
        on_chain_id: None,
    });
    let mut manager = TaskManager {
        client: client.clone(),
        config,
        detectors: HashMap::new(),
        model_pubkeys: HashMap::new(),
        pending_reveals: Mutex::new(RevealStore::open(state).unwrap()),
        monitoring: Arc::new(Monitoring::new(Duration::from_secs(1)).unwrap()),
    };
    manager
        .detectors
        .insert("test".into(), Arc::new(SlowDetector::default()));
    (manager, client, dir)
}

#[tokio::test]
async fn four_two_second_tasks_finish_together() {
    let (manager, client, dir) = fixture().await;
    let worker = Arc::new(manager);
    let complete = async {
        while client.requests.lock().unwrap().len() < 4 {
            client.finished.notified().await;
        }
    };
    tokio::select! {
        result = worker.clone().run_loop() => panic!("worker stopped: {result:?}"),
        // Sequential would take 8 s; leave headroom for loaded CI runners.
        result = timeout(Duration::from_secs(6), complete) => result.unwrap(),
    }
    assert_eq!(client.requests.lock().unwrap().len(), 4);
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    assert_eq!(worker.monitoring.committed.get(), 4);
    assert_eq!(worker.monitoring.pending_reveals.get(), 4);
}

#[tokio::test]
async fn reveals_while_another_inference_is_stalled() {
    let (mut manager, client, _dir) = fixture().await;
    let detector = Arc::new(SlowDetector {
        stall_after_first: true,
        ..Default::default()
    });
    manager.detectors.insert("test".into(), detector.clone());
    let worker = Arc::new(manager);
    let revealed = async {
        client.finished.notified().await;
        detector.stalled.notified().await;
        assert_eq!(client.reveals.load(SeqCst), 0);
        client.clock.store(10, SeqCst);
        client.revealed.notified().await;
    };
    // The next poll is a minute away, and the remaining tasks never finish.
    tokio::select! {
        result = worker.run_loop() => panic!("worker stopped: {result:?}"),
        result = timeout(Duration::from_secs(4), revealed) => result.unwrap(),
    }
    assert_eq!(client.requests.lock().unwrap().len(), 1);
    assert_eq!(client.reveals.load(SeqCst), 1);
}

#[tokio::test]
async fn hash_mismatch_removes_media_without_commit() {
    let (manager, client, dir) = fixture().await;
    let mut task = client.tasks[0].clone();
    task.content_hash = "00".repeat(32);
    let err = manager
        .process_task(task.request_id.parse().unwrap(), task)
        .await
        .err()
        .unwrap();
    assert!(err.to_string().contains("Content hash mismatch"));
    assert_eq!(client.requests.lock().unwrap().len(), 0);
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn timeout_kills_child_and_removes_media_without_commit() {
    let (mut manager, client, dir) = fixture().await;
    manager.config.worker.task_timeout = 1;
    let pid = dir.path().join("pid");
    let detector = crate::inference::ExternalDetector::new(
        "test".into(),
        "sh".into(),
        vec![
            "-c".into(),
            r#"echo $$ > "$0"; exec sleep 60"#.into(),
            pid.display().to_string(),
        ],
        vec![],
    );
    manager.detectors.insert("test".into(), Arc::new(detector));
    let err = manager
        .process_task(
            client.tasks[0].request_id.parse().unwrap(),
            client.tasks[0].clone(),
        )
        .await
        .err()
        .unwrap();
    assert!(err.is::<tokio::time::error::Elapsed>());
    let child = std::fs::read_to_string(&pid).unwrap();
    let proc = std::path::PathBuf::from(format!("/proc/{}", child.trim()));
    timeout(Duration::from_secs(2), async {
        while proc.exists() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(client.requests.lock().unwrap().len(), 0);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[tokio::test]
async fn startup_sweeps_only_stale_media() {
    let (mut manager, _, dir) = fixture().await;
    let media = dir.path().join("old.media");
    let other = dir.path().join("other.txt");
    std::fs::write(&media, []).unwrap();
    std::fs::write(&other, []).unwrap();
    manager.sweep_media().await.unwrap();
    assert!(media.exists());
    manager.config.storage.cleanup_after_seconds = 0;
    manager.sweep_media().await.unwrap();
    assert!(!media.exists());
    assert!(other.exists());
}

#[tokio::test]
async fn expired_reveal_is_discarded_at_cluster_deadline() {
    let (manager, client, _dir) = fixture().await;
    manager
        .pending_reveals
        .lock()
        .await
        .save(
            Pubkey::new_unique(),
            PendingReveal {
                result: DummyDetector::new("test".into(), vec![])
                    .analyze(Path::new("unused"))
                    .await
                    .unwrap(),
                salt: [0; 16],
                commit_deadline: 10,
                deadline: 20,
                model_id: "test".into(),
                model_pubkey: Pubkey::default(),
            },
        )
        .unwrap();
    manager.process_pending_reveals().await.unwrap();
    assert_eq!(manager.pending_reveals.lock().await.len(), 1);
    client.clock.store(20, SeqCst);
    manager.process_pending_reveals().await.unwrap();
    assert!(manager.pending_reveals.lock().await.is_empty());
    assert_eq!(client.reveals.load(SeqCst), 0);
    assert_eq!(manager.monitoring.failed.get(), 1);
}

#[tokio::test]
async fn committed_task_is_saved_until_revealed() {
    let (manager, client, _dir) = fixture().await;
    let task = client.tasks[0].clone();
    manager
        .process_task(task.request_id.parse().unwrap(), task)
        .await
        .unwrap();
    assert_eq!(manager.pending_reveals.lock().await.len(), 1);
    client.clock.store(10, SeqCst);
    manager.process_pending_reveals().await.unwrap();
    assert_eq!(client.reveals.load(SeqCst), 1);
    assert!(manager.pending_reveals.lock().await.is_empty());
    assert_eq!(manager.monitoring.revealed.get(), 1);
    assert_eq!(manager.monitoring.pending_reveals.get(), 0);
}
