use crate::error::ErrorEnvelope;
use crate::openapi::ApiDoc;
use app::health::{HealthReport, HealthService, ReadinessProbe};
use axum::extract::{Request, State};
use axum::http::header::{HeaderName, HeaderValue};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Json, Router};
use domain::HealthStatus;
use std::sync::Arc;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use uuid::Uuid;

pub const REQUEST_ID_HEADER: &str = "x-request-id";
const MAX_REQUEST_ID_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestId(pub String);

pub fn build_router<P>(health_service: Arc<HealthService<P>>) -> Router
where
    P: ReadinessProbe + Send + Sync + 'static,
{
    Router::new()
        .route("/api/v1/health", get(health_handler::<P>))
        .route("/api/v1/openapi.json", get(openapi_handler))
        .fallback(not_found_handler)
        .with_state(health_service)
        .layer(
            TraceLayer::new_for_http().make_span_with(|request: &Request| {
                let request_id = request
                    .extensions()
                    .get::<RequestId>()
                    .map(|id| id.0.as_str())
                    .unwrap_or("unknown");
                tracing::info_span!(
                    "http_request",
                    method = %request.method(),
                    uri = %request.uri(),
                    request_id = %request_id,
                )
            }),
        )
        .layer(middleware::from_fn(request_id_middleware))
}

#[utoipa::path(
    get,
    path = "/api/v1/health",
    tag = "health",
    responses(
        (status = 200, description = "All dependencies are healthy", body = HealthReport),
        (status = 503, description = "One or more dependencies are degraded", body = HealthReport)
    )
)]
pub async fn health_handler<P>(
    State(health_service): State<Arc<HealthService<P>>>,
) -> (StatusCode, Json<HealthReport>)
where
    P: ReadinessProbe + Send + Sync + 'static,
{
    let report = health_service.check().await;
    let status = match report.status {
        HealthStatus::Ok => StatusCode::OK,
        HealthStatus::Degraded => StatusCode::SERVICE_UNAVAILABLE,
    };
    (status, Json(report))
}

async fn openapi_handler() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}

async fn not_found_handler(
    req_id: Option<Extension<RequestId>>,
) -> (StatusCode, Json<ErrorEnvelope>) {
    let request_id = req_id
        .map(|Extension(id)| id.0)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    (
        StatusCode::NOT_FOUND,
        Json(ErrorEnvelope::new(
            "NOT_FOUND",
            "The requested resource was not found",
            request_id,
        )),
    )
}

async fn request_id_middleware(mut request: Request, next: Next) -> Response {
    let header_name = HeaderName::from_static(REQUEST_ID_HEADER);
    let request_id = request
        .headers()
        .get(&header_name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= MAX_REQUEST_ID_LEN)
        .filter(|value| HeaderValue::from_str(value).is_ok())
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    request
        .extensions_mut()
        .insert(RequestId(request_id.clone()));

    let mut response = next.run(request).await;
    if let Ok(header_value) = HeaderValue::from_str(&request_id) {
        response.headers_mut().insert(header_name, header_value);
    }
    response
}
