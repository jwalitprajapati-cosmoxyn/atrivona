pub mod auth;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DependencyStatus {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Ok,
    Degraded,
}

pub fn aggregate_health(db: DependencyStatus, redis: DependencyStatus) -> HealthStatus {
    match (db, redis) {
        (DependencyStatus::Up, DependencyStatus::Up) => HealthStatus::Ok,
        _ => HealthStatus::Degraded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_health_is_ok_only_when_both_dependencies_are_up() {
        assert_eq!(
            aggregate_health(DependencyStatus::Up, DependencyStatus::Up),
            HealthStatus::Ok
        );
        assert_eq!(
            aggregate_health(DependencyStatus::Down, DependencyStatus::Up),
            HealthStatus::Degraded
        );
        assert_eq!(
            aggregate_health(DependencyStatus::Up, DependencyStatus::Down),
            HealthStatus::Degraded
        );
        assert_eq!(
            aggregate_health(DependencyStatus::Down, DependencyStatus::Down),
            HealthStatus::Degraded
        );
    }
}
