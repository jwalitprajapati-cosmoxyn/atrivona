use api::routes::build_router;
use app::health::{HealthService, ReadinessProbe};
use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::DependencyStatus;
use std::io;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::fmt::MakeWriter;

struct UpProbe;

#[async_trait]
impl ReadinessProbe for UpProbe {
    async fn check_postgres(&self) -> DependencyStatus {
        DependencyStatus::Up
    }

    async fn check_redis(&self) -> DependencyStatus {
        DependencyStatus::Up
    }
}

#[derive(Clone, Default)]
struct SharedBuf(Arc<Mutex<Vec<u8>>>);

struct BufGuard(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufGuard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("buf lock").extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for SharedBuf {
    type Writer = BufGuard;

    fn make_writer(&'a self) -> Self::Writer {
        BufGuard(Arc::clone(&self.0))
    }
}

#[tokio::test]
async fn trace_layer_span_includes_request_id() {
    let buf = SharedBuf::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buf.clone())
        .with_ansi(false)
        .with_span_events(FmtSpan::NEW | FmtSpan::CLOSE)
        .with_max_level(tracing::Level::INFO)
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("set global tracing subscriber");

    let app = build_router(Arc::new(HealthService::new(UpProbe)));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("x-request-id", "span-trace-789")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("call router");

    assert_eq!(response.status(), StatusCode::OK);
    let logs = String::from_utf8(buf.0.lock().expect("buf lock").clone()).expect("utf8 logs");
    assert!(
        logs.contains("http_request") && logs.contains("span-trace-789"),
        "expected http_request span log with request_id, got: {logs}"
    );
}
