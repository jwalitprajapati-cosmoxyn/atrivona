use app::health::ReadinessProbe;
use async_trait::async_trait;
use domain::DependencyStatus;
use redis::aio::MultiplexedConnection;
use sqlx::PgPool;
use std::time::Duration;
use tokio::sync::Mutex;

pub struct LiveReadinessProbe {
    pg_pool: PgPool,
    redis_client: redis::Client,
    redis_conn: Mutex<Option<MultiplexedConnection>>,
    timeout: Duration,
}

impl LiveReadinessProbe {
    pub fn new(pg_pool: PgPool, redis_client: redis::Client, timeout: Duration) -> Self {
        Self {
            pg_pool,
            redis_client,
            redis_conn: Mutex::new(None),
            timeout,
        }
    }

    async fn ping_redis(&self) -> Result<String, redis::RedisError> {
        let cached = self.redis_conn.lock().await.clone();
        if let Some(mut conn) = cached {
            match redis::cmd("PING").query_async::<String>(&mut conn).await {
                Ok(pong) => return Ok(pong),
                Err(err) => {
                    *self.redis_conn.lock().await = None;
                    return Err(err);
                }
            }
        }

        let mut conn = self.redis_client.get_multiplexed_async_connection().await?;
        let pong: String = redis::cmd("PING").query_async(&mut conn).await?;
        *self.redis_conn.lock().await = Some(conn);
        Ok(pong)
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
        match tokio::time::timeout(self.timeout, self.ping_redis()).await {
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
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Instant;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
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

    fn parse_resp_commands(data: &[u8]) -> Option<(Vec<Vec<String>>, usize)> {
        let mut pos = 0;
        let mut commands = Vec::new();
        while pos < data.len() {
            if data[pos] != b'*' {
                return None;
            }
            let line_end = data[pos..].windows(2).position(|w| w == b"\r\n")?;
            let count_str = std::str::from_utf8(&data[pos + 1..pos + line_end]).ok()?;
            let count: usize = count_str.parse().ok()?;
            let mut cursor = pos + line_end + 2;
            let mut args = Vec::with_capacity(count);
            for _ in 0..count {
                if cursor >= data.len() || data[cursor] != b'$' {
                    return Some((commands, pos));
                }
                let len_end = match data[cursor..].windows(2).position(|w| w == b"\r\n") {
                    Some(v) => v,
                    None => return Some((commands, pos)),
                };
                let len_str = std::str::from_utf8(&data[cursor + 1..cursor + len_end]).ok()?;
                let bulk_len: usize = len_str.parse().ok()?;
                let start = cursor + len_end + 2;
                let end = start + bulk_len;
                if end + 2 > data.len() {
                    return Some((commands, pos));
                }
                let arg = String::from_utf8_lossy(&data[start..end]).into_owned();
                args.push(arg);
                cursor = end + 2;
            }
            commands.push(args);
            pos = cursor;
        }
        Some((commands, pos))
    }

    async fn spawn_fake_redis(
        accept_count: Arc<AtomicUsize>,
        drop_next_ping: Arc<AtomicBool>,
    ) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind fake redis listener");
        let addr = listener.local_addr().expect("fake redis addr");
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                accept_count.fetch_add(1, Ordering::SeqCst);
                let drop_flag = Arc::clone(&drop_next_ping);
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let mut pending = Vec::new();
                    loop {
                        match socket.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                pending.extend_from_slice(&buf[..n]);
                                let Some((commands, consumed)) = parse_resp_commands(&pending)
                                else {
                                    break;
                                };
                                pending.drain(..consumed);
                                let mut should_close = false;
                                for args in commands {
                                    let cmd = args
                                        .first()
                                        .map(|s| s.to_ascii_uppercase())
                                        .unwrap_or_default();
                                    let reply: &[u8] = match cmd.as_str() {
                                        "PING" => {
                                            if drop_flag.swap(false, Ordering::SeqCst) {
                                                should_close = true;
                                                break;
                                            }
                                            b"+PONG\r\n"
                                        }
                                        "HELLO" => b"-ERR unknown command 'HELLO'\r\n",
                                        _ => b"+OK\r\n",
                                    };
                                    if socket.write_all(reply).await.is_err() {
                                        should_close = true;
                                        break;
                                    }
                                }
                                if should_close {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });
        (addr, task)
    }

    #[tokio::test]
    async fn live_probe_reuses_redis_connection_across_healthy_checks() {
        let accept_count = Arc::new(AtomicUsize::new(0));
        let drop_next_ping = Arc::new(AtomicBool::new(false));
        let (addr, task) = spawn_fake_redis(Arc::clone(&accept_count), drop_next_ping).await;

        let timeout = Duration::from_secs(1);
        let pg_pool = PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1:1/nonexistent")
            .expect("valid postgres url");
        let redis_client = redis::Client::open(format!("redis://{addr}")).expect("valid redis url");
        let probe = LiveReadinessProbe::new(pg_pool, redis_client, timeout);

        assert_eq!(probe.check_redis().await, DependencyStatus::Up);
        assert_eq!(probe.check_redis().await, DependencyStatus::Up);
        assert_eq!(
            accept_count.load(Ordering::SeqCst),
            1,
            "expected second health check to reuse cached multiplexed connection"
        );

        task.abort();
    }

    #[tokio::test]
    async fn live_probe_reconnects_after_redis_connection_drop() {
        let accept_count = Arc::new(AtomicUsize::new(0));
        let drop_next_ping = Arc::new(AtomicBool::new(false));
        let (addr, task) =
            spawn_fake_redis(Arc::clone(&accept_count), Arc::clone(&drop_next_ping)).await;

        let timeout = Duration::from_secs(1);
        let pg_pool = PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1:1/nonexistent")
            .expect("valid postgres url");
        let redis_client = redis::Client::open(format!("redis://{addr}")).expect("valid redis url");
        let probe = LiveReadinessProbe::new(pg_pool, redis_client, timeout);

        assert_eq!(probe.check_redis().await, DependencyStatus::Up);
        drop_next_ping.store(true, Ordering::SeqCst);
        assert_eq!(probe.check_redis().await, DependencyStatus::Down);
        assert_eq!(probe.check_redis().await, DependencyStatus::Up);
        assert!(
            accept_count.load(Ordering::SeqCst) >= 2,
            "expected probe to open a new connection after cached connection dropped"
        );

        task.abort();
    }
}
