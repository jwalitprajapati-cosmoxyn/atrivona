use api::config::AppConfig;
use api::routes::build_router;
use app::health::HealthService;
use infra::probe::LiveReadinessProbe;
use infra::shutdown::shutdown_signal;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

const READINESS_TIMEOUT: Duration = Duration::from_secs(2);

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    dotenvy::dotenv().ok();

    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(env_filter).init();

    let config = AppConfig::from_env()?;

    let pg_pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(READINESS_TIMEOUT)
        .connect_lazy(&config.database_url)?;

    if config.run_migrations_on_boot {
        tracing::info!("running baseline database migrations on startup");
        sqlx::migrate!("../../migrations").run(&pg_pool).await?;
    }

    let redis_client = redis::Client::open(config.redis_url.as_str())?;
    let probe = LiveReadinessProbe::new(pg_pool, redis_client, READINESS_TIMEOUT);
    let health_service = Arc::new(HealthService::new(probe));
    let router = build_router(health_service);

    let listener = TcpListener::bind((config.api_host.as_str(), config.api_port)).await?;
    let addr = listener.local_addr()?;
    tracing::info!(%addr, app_env = ?config.app_env, "api server listening");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal("api server"))
        .await?;

    tracing::info!("api server shut down cleanly");
    Ok(())
}
