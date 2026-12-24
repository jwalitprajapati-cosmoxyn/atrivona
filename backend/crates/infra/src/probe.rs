use app::health::ReadinessProbe;
use async_trait::async_trait;
use domain::DependencyStatus;
use sqlx::PgPool;
use std::time::Duration;

pub struct LiveReadinessProbe {
    pg_pool: PgPool,
    redis_client: redis::Client,
    timeout: Duration,
}

impl LiveReadinessProbe {
    pub fn new(pg_pool: PgPool, redis_client: redis::Client, timeout: Duration) -> Self {
        Self {
            pg_pool,
            redis_client,
            timeout,
        }
    }
}

#[async_trait]
impl ReadinessProbe for LiveReadinessProbe {
    async fn check_postgres(&self) -> DependencyStatus {
        let query = sqlx::query("SELECT 1").execute(&self.pg_pool);
        match tokio::time::timeout(self.timeout, query).await {
            Ok(Ok(_)) => DependencyStatus::Up,
            Ok(Err(err)) => {
                tracing::warn!(error = %err, "postgres readiness check failed");
                DependencyStatus::Down
            }
            Err(_) => {
                tracing::warn!(timeout = ?self.timeout, "postgres readiness check timed out");
                DependencyStatus::Down
            }
        }
    }

    async fn check_redis(&self) -> DependencyStatus {
        let ping = async {
            let mut conn = self.redis_client.get_multiplexed_async_connection().await?;
            let pong: String = redis::cmd("PING").query_async(&mut conn).await?;
            Ok::<_, redis::RedisError>(pong)
        };
        match tokio::time::timeout(self.timeout, ping).await {
            Ok(Ok(pong)) if pong.eq_ignore_ascii_case("PONG") => DependencyStatus::Up,
            Ok(Ok(other)) => {
                tracing::warn!(response = %other, "redis readiness check returned unexpected response");
                DependencyStatus::Down
            }
            Ok(Err(err)) => {
                tracing::warn!(error = %err, "redis readiness check failed");
                DependencyStatus::Down
            }
            Err(_) => {
                tracing::warn!(timeout = ?self.timeout, "redis readiness check timed out");
                DependencyStatus::Down
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;
    use std::time::Instant;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn live_probe_times_out_and_reports_down_for_unreachable_endpoints() {
        let timeout = Duration::from_millis(200);
        let pg_pool = PgPoolOptions::new()
            .acquire_timeout(timeout)
            .connect_lazy("postgres://127.0.0.1:1/nonexistent")
            .expect("valid postgres url");
        let redis_client = redis::Client::open("redis://127.0.0.1:1").expect("valid redis url");
        let probe = LiveReadinessProbe::new(pg_pool, redis_client, timeout);

        let started = Instant::now();
        let (pg, redis) = tokio::join!(probe.check_postgres(), probe.check_redis());
        let elapsed = started.elapsed();

        assert_eq!(pg, DependencyStatus::Down);
        assert_eq!(redis, DependencyStatus::Down);
        assert!(
            elapsed < Duration::from_millis(1500),
            "probe took too long: {elapsed:?}"
        );
    }

    #[tokio::test]
    async fn live_probe_times_out_and_reports_down_for_hanging_endpoints() {
        let pg_listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind hanging pg listener");
        let pg_addr = pg_listener.local_addr().expect("pg local addr");
        let pg_task = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((stream, _)) = pg_listener.accept().await {
                held.push(stream);
            }
        });

        let redis_listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind hanging redis listener");
        let redis_addr = redis_listener.local_addr().expect("redis local addr");
        let redis_task = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((stream, _)) = redis_listener.accept().await {
                held.push(stream);
            }
        });

        let timeout = Duration::from_millis(200);
        let pg_pool = PgPoolOptions::new()
            .acquire_timeout(Duration::from_secs(10))
            .connect_lazy(&format!("postgres://{pg_addr}/nonexistent?sslmode=disable"))
            .expect("valid postgres url");
        let redis_client =
            redis::Client::open(format!("redis://{redis_addr}")).expect("valid redis url");
        let probe = LiveReadinessProbe::new(pg_pool, redis_client, timeout);

        let started = Instant::now();
        let (pg, redis) = tokio::join!(probe.check_postgres(), probe.check_redis());
        let elapsed = started.elapsed();

        pg_task.abort();
        redis_task.abort();

        assert_eq!(pg, DependencyStatus::Down);
        assert_eq!(redis, DependencyStatus::Down);
        assert!(
            elapsed < Duration::from_millis(1500),
            "hanging probe took too long: {elapsed:?}"
        );
    }
}
