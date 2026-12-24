use api::routes::build_router;
use app::health::{HealthService, ReadinessProbe};
use async_trait::async_trait;
use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use domain::DependencyStatus;
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;

struct StubProbe {
    postgres: DependencyStatus,
    redis: DependencyStatus,
}

#[async_trait]
impl ReadinessProbe for StubProbe {
    async fn check_postgres(&self) -> DependencyStatus {
        self.postgres
    }

    async fn check_redis(&self) -> DependencyStatus {
        self.redis
    }
}

fn router_with(postgres: DependencyStatus, redis: DependencyStatus) -> axum::Router {
    let service = Arc::new(HealthService::new(StubProbe { postgres, redis }));
    build_router(service)
}

async fn read_json(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read response body");
    serde_json::from_slice(&bytes).expect("parse json response body")
}

#[tokio::test]
async fn health_returns_200_when_postgres_and_redis_are_up() {
    let app = router_with(DependencyStatus::Up, DependencyStatus::Up);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("call router");

    assert_eq!(response.status(), StatusCode::OK);
    let req_id = response
        .headers()
        .get("x-request-id")
        .expect("x-request-id header must be present")
        .to_str()
        .expect("valid header string");
    assert!(!req_id.trim().is_empty());

    let body = read_json(response).await;
    assert_eq!(
        body,
        json!({
            "status": "ok",
            "postgres": "up",
            "redis": "up"
        })
    );
}

#[tokio::test]
async fn health_returns_503_when_postgres_is_down() {
    let app = router_with(DependencyStatus::Down, DependencyStatus::Up);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("call router");

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(response.headers().contains_key("x-request-id"));
    let body = read_json(response).await;
    assert_eq!(
        body,
        json!({
            "status": "degraded",
            "postgres": "down",
            "redis": "up"
        })
    );
}

#[tokio::test]
async fn health_returns_503_when_redis_is_down() {
    let app = router_with(DependencyStatus::Up, DependencyStatus::Down);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("call router");

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(response.headers().contains_key("x-request-id"));
    let body = read_json(response).await;
    assert_eq!(
        body,
        json!({
            "status": "degraded",
            "postgres": "up",
            "redis": "down"
        })
    );
}

#[tokio::test]
async fn unknown_route_returns_json_error_envelope_404() {
    let app = router_with(DependencyStatus::Up, DependencyStatus::Up);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/does-not-exist")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("call router");

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let header_req_id = response
        .headers()
        .get("x-request-id")
        .expect("x-request-id header must be present on 404")
        .to_str()
        .expect("valid header string")
        .to_string();
    assert!(!header_req_id.trim().is_empty());

    let body = read_json(response).await;
    assert_eq!(body["code"], "NOT_FOUND");
    assert!(!body["message"].as_str().unwrap_or("").is_empty());
    assert_eq!(body["request_id"], header_req_id);
    assert!(body.get("field_errors").is_none());
}

#[tokio::test]
async fn incoming_request_id_is_preserved_on_health_and_404() {
    let app = router_with(DependencyStatus::Up, DependencyStatus::Up);
    let health_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("x-request-id", "trace-abc-123")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("call health");
    assert_eq!(
        health_resp
            .headers()
            .get("x-request-id")
            .and_then(|v| v.to_str().ok()),
        Some("trace-abc-123")
    );

    let not_found_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/does-not-exist")
                .header("x-request-id", "trace-404-xyz")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("call 404");
    assert_eq!(not_found_resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        not_found_resp
            .headers()
            .get("x-request-id")
            .and_then(|v| v.to_str().ok()),
        Some("trace-404-xyz")
    );
    let body = read_json(not_found_resp).await;
    assert_eq!(body["request_id"], "trace-404-xyz");
}

#[tokio::test]
async fn openapi_endpoint_includes_health_path() {
    let app = router_with(DependencyStatus::Up, DependencyStatus::Up);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/openapi.json")
                .body(Body::empty())
                .expect("build request"),
        )
        .await
        .expect("call router");

    assert_eq!(response.status(), StatusCode::OK);
    let body = read_json(response).await;
    assert!(body["paths"]["/api/v1/health"]["get"].is_object());
    assert!(body["paths"]["/api/v1/health"]["get"]["responses"]["200"].is_object());
    assert!(body["paths"]["/api/v1/health"]["get"]["responses"]["503"].is_object());
    assert!(
        !body["info"]["description"]
            .as_str()
            .unwrap_or("")
            .trim()
            .is_empty(),
        "OpenAPI info.description must be non-empty"
    );
    assert!(
        !body["info"]["license"]["name"]
            .as_str()
            .unwrap_or("")
            .trim()
            .is_empty(),
        "OpenAPI info.license.name must be non-empty"
    );
}
