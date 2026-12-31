//! Loopback health checks and per-worker Prometheus metrics.
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use axum::{
    extract::State,
    http::{header, StatusCode},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use prometheus::{
    register_histogram_vec_with_registry, register_int_counter_vec_with_registry,
    register_int_counter_with_registry, register_int_gauge_with_registry, Encoder, HistogramVec,
    IntCounter, IntGauge, Registry, TextEncoder,
};
use serde_json::json;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::config::MonitoringConfig;

pub struct Monitoring {
    last_poll: Mutex<Option<Instant>>,
    stale_after: Duration,
    registry: Registry,
    pub tasks_in_progress: IntGauge,
    pub models_loaded: IntGauge,
    pub pending_reveals: IntGauge,
    pub committed: IntCounter,
    pub revealed: IntCounter,
    pub skipped: IntCounter,
    pub failed: IntCounter,
    pub inference: HistogramVec,
    pub commit_failures: IntCounter,
    pub reveal_failures: IntCounter,
}

impl Monitoring {
    pub fn new(poll_interval: Duration) -> Result<Self> {
        let registry = Registry::new();
        let tasks = register_int_counter_vec_with_registry!(
            "dfpn_tasks_total",
            "Task outcomes by status",
            &["status"],
            registry
        )?;
        Ok(Self {
            last_poll: Mutex::new(None),
            stale_after: poll_interval.saturating_mul(3),
            tasks_in_progress: IntGauge::new("dfpn_tasks_in_progress", "Active tasks")?,
            models_loaded: IntGauge::new("dfpn_models_loaded", "Initialized detectors")?,
            pending_reveals: register_int_gauge_with_registry!(
                "dfpn_pending_reveals",
                "Commitments awaiting reveal",
                registry
            )?,
            committed: tasks.with_label_values(&["committed"]),
            revealed: tasks.with_label_values(&["revealed"]),
            skipped: tasks.with_label_values(&["skipped"]),
            failed: tasks.with_label_values(&["failed"]),
            inference: register_histogram_vec_with_registry!(
                "dfpn_inference_duration_seconds",
                "Detector execution time in seconds",
                &["model"],
                registry
            )?,
            commit_failures: register_int_counter_with_registry!(
                "dfpn_commit_failures_total",
                "Failed commit attempts",
                registry
            )?,
            reveal_failures: register_int_counter_with_registry!(
                "dfpn_reveal_failures_total",
                "Failed reveal attempts",
                registry
            )?,
            registry,
        })
    }

    pub fn poll_succeeded(&self) {
        *self.last_poll.lock().unwrap() = Some(Instant::now());
    }

    fn routes(self: &Arc<Self>) -> (Router, Router) {
        (
            Router::new()
                .route("/health", get(health))
                .with_state(self.clone()),
            Router::new()
                .route("/metrics", get(metrics))
                .with_state(self.clone()),
        )
    }

    pub async fn start(
        self: &Arc<Self>,
        config: &MonitoringConfig,
    ) -> Result<JoinHandle<std::io::Result<()>>> {
        let health = TcpListener::bind((Ipv4Addr::LOCALHOST, config.health_port))
            .await
            .with_context(|| format!("Cannot bind health port {}", config.health_port))?;
        let metrics = TcpListener::bind((Ipv4Addr::LOCALHOST, config.metrics_port))
            .await
            .with_context(|| format!("Cannot bind metrics port {}", config.metrics_port))?;
        let (health_app, metrics_app) = self.routes();
        Ok(tokio::spawn(async move {
            tokio::select! {
                result = axum::serve(health, health_app) => result,
                result = axum::serve(metrics, metrics_app) => result,
            }
        }))
    }
}

async fn health(State(state): State<Arc<Monitoring>>) -> impl IntoResponse {
    let healthy = state
        .last_poll
        .lock()
        .unwrap()
        .is_some_and(|last| last.elapsed() <= state.stale_after);
    let (code, status) = if healthy {
        (StatusCode::OK, "healthy")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "unhealthy")
    };
    (
        code,
        Json(json!({
            "status": status,
            "tasks_in_progress": state.tasks_in_progress.get(),
            "pending_reveals": state.pending_reveals.get(),
            "models_loaded": state.models_loaded.get(),
        })),
    )
}

async fn metrics(State(state): State<Arc<Monitoring>>) -> Result<impl IntoResponse, StatusCode> {
    let encoder = TextEncoder::new();
    let body = encoder
        .encode_to_string(&state.registry.gather())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((
        [(header::CONTENT_TYPE, encoder.format_type().to_owned())],
        body,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{to_bytes, Body},
        http::Request,
    };
    use tower::ServiceExt;

    async fn get(router: Router, path: &str) -> (StatusCode, String) {
        let request = Request::get(path).body(Body::empty()).unwrap();
        let response = router.oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn monitoring_routes_report_activity_and_stale_polls() {
        let state = Arc::new(Monitoring::new(Duration::from_secs(5)).unwrap());
        let (health, metrics) = state.routes();
        assert_eq!(
            get(health.clone(), "/health").await.0,
            StatusCode::SERVICE_UNAVAILABLE
        );

        state.poll_succeeded();
        state.models_loaded.set(2);
        state.tasks_in_progress.inc();
        state.pending_reveals.set(3);
        state.committed.inc();
        state.inference.with_label_values(&["dummy"]).observe(0.5);
        let (status, body) = get(health.clone(), "/health").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&body).unwrap(),
            json!({"status":"healthy", "tasks_in_progress":1, "pending_reveals":3, "models_loaded":2})
        );

        *state.last_poll.lock().unwrap() = Some(Instant::now() - Duration::from_secs(16));
        assert_eq!(
            get(health, "/health").await.0,
            StatusCode::SERVICE_UNAVAILABLE
        );
        let (status, body) = get(metrics, "/metrics").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(r#"dfpn_tasks_total{status="committed"} 1"#));
        assert!(body.contains(r#"dfpn_inference_duration_seconds_count{model="dummy"} 1"#));
        assert!(body.contains("dfpn_pending_reveals 3"));
        assert!(body.contains("dfpn_commit_failures_total 0"));
        assert!(body.contains("dfpn_reveal_failures_total 0"));
    }
}
