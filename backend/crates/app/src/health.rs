use async_trait::async_trait;
use domain::{aggregate_health, DependencyStatus, HealthStatus};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[async_trait]
pub trait ReadinessProbe: Send + Sync {
    async fn check_postgres(&self) -> DependencyStatus;
    async fn check_redis(&self) -> DependencyStatus;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HealthReport {
    pub status: HealthStatus,
    pub postgres: DependencyStatus,
    pub redis: DependencyStatus,
}

pub struct HealthService<P> {
    probe: P,
}

impl<P: ReadinessProbe> HealthService<P> {
    pub fn new(probe: P) -> Self {
        Self { probe }
    }

    pub async fn check(&self) -> HealthReport {
        let (postgres, redis) = tokio::join!(self.probe.check_postgres(), self.probe.check_redis());
        HealthReport {
            status: aggregate_health(postgres, redis),
            postgres,
            redis,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::Barrier;

    struct FakeProbe {
        postgres: DependencyStatus,
        redis: DependencyStatus,
    }

    #[async_trait]
    impl ReadinessProbe for FakeProbe {
        async fn check_postgres(&self) -> DependencyStatus {
            self.postgres
        }

        async fn check_redis(&self) -> DependencyStatus {
            self.redis
        }
    }

    struct BarrierProbe {
        barrier: Arc<Barrier>,
    }

    #[async_trait]
    impl ReadinessProbe for BarrierProbe {
        async fn check_postgres(&self) -> DependencyStatus {
            self.barrier.wait().await;
            DependencyStatus::Up
        }

        async fn check_redis(&self) -> DependencyStatus {
            self.barrier.wait().await;
            DependencyStatus::Up
        }
    }

    #[tokio::test]
    async fn health_service_reports_ok_when_probe_up() {
        let service = HealthService::new(FakeProbe {
            postgres: DependencyStatus::Up,
            redis: DependencyStatus::Up,
        });

        let report = service.check().await;

        assert_eq!(
            report,
            HealthReport {
                status: HealthStatus::Ok,
                postgres: DependencyStatus::Up,
                redis: DependencyStatus::Up,
            }
        );
    }

    #[tokio::test]
    async fn health_service_reports_degraded_when_postgres_down() {
        let service = HealthService::new(FakeProbe {
            postgres: DependencyStatus::Down,
            redis: DependencyStatus::Up,
        });

        let report = service.check().await;

        assert_eq!(
            report,
            HealthReport {
                status: HealthStatus::Degraded,
                postgres: DependencyStatus::Down,
                redis: DependencyStatus::Up,
            }
        );
    }

    #[tokio::test]
    async fn health_service_runs_dependency_checks_concurrently() {
        let service = HealthService::new(BarrierProbe {
            barrier: Arc::new(Barrier::new(2)),
        });

        let report = tokio::time::timeout(Duration::from_millis(500), service.check())
            .await
            .expect("postgres and redis checks must run concurrently");

        assert_eq!(report.status, HealthStatus::Ok);
    }
}
