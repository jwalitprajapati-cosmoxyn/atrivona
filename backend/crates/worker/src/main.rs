use infra::shutdown::shutdown_signal;
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;
use tracing_subscriber::EnvFilter;
use worker::config::WorkerConfig;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    dotenvy::dotenv().ok();

    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(env_filter).init();

    let config = WorkerConfig::from_env()?;

    // Validate datastore URLs and construct lazy clients without requiring live sockets on boot.
    let _pg_pool = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_secs(2))
        .connect_lazy(&config.database_url)?;
    let _redis_client = redis::Client::open(config.redis_url.as_str())?;

    tracing::info!(
        app_env = ?config.app_env,
        heartbeat_secs = config.heartbeat_secs,
        "worker started"
    );

    let mut heartbeat = tokio::time::interval(Duration::from_secs(config.heartbeat_secs));
    heartbeat.tick().await;

    let shutdown = shutdown_signal("worker");
    tokio::pin!(shutdown);

    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                tracing::info!(app_env = ?config.app_env, "worker heartbeat");
            }
            _ = &mut shutdown => {
                break;
            }
        }
    }

    tracing::info!("worker shut down cleanly");
    Ok(())
}
