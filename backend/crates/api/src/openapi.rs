use crate::error::ErrorEnvelope;
use app::health::HealthReport;
use domain::{DependencyStatus, HealthStatus};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    info(title = "Atrivona Admin API", version = "0.1.0"),
    paths(crate::routes::health_handler),
    components(schemas(DependencyStatus, HealthStatus, HealthReport, ErrorEnvelope))
)]
pub struct ApiDoc;
