use infra::config::required_non_empty;
pub use infra::config::{AppEnv, ConfigError};

const DEFAULT_HEARTBEAT_SECS: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerConfig {
    pub app_env: AppEnv,
    pub database_url: String,
    pub redis_url: String,
    pub heartbeat_secs: u64,
}

impl WorkerConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_map(|key| std::env::var(key).ok())
    }

    pub fn from_env_map(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let app_env = AppEnv::parse(get("APP_ENV"))?;
        let database_url = required_non_empty(&get, "DATABASE_URL")?;
        let redis_url = required_non_empty(&get, "REDIS_URL")?;
        let heartbeat_secs = match get("WORKER_HEARTBEAT_SECS") {
            Some(value) => {
                let parsed = value
                    .trim()
                    .parse::<u64>()
                    .map_err(|err| ConfigError::Invalid {
                        name: "WORKER_HEARTBEAT_SECS",
                        reason: err.to_string(),
                    })?;
                if parsed == 0 {
                    return Err(ConfigError::Invalid {
                        name: "WORKER_HEARTBEAT_SECS",
                        reason: "heartbeat interval must be greater than 0".to_string(),
                    });
                }
                parsed
            }
            None => DEFAULT_HEARTBEAT_SECS,
        };

        Ok(Self {
            app_env,
            database_url,
            redis_url,
            heartbeat_secs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn from_env_map_fails_when_redis_url_missing() {
        let err = WorkerConfig::from_env_map(lookup(&[(
            "DATABASE_URL",
            "postgres://user:pass@127.0.0.1:5432/atrivona",
        )]))
        .expect_err("missing REDIS_URL should fail");
        assert!(
            err.to_string().contains("REDIS_URL"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn from_env_map_fails_when_database_url_missing() {
        let err = WorkerConfig::from_env_map(lookup(&[("REDIS_URL", "redis://127.0.0.1:6379")]))
            .expect_err("missing DATABASE_URL should fail");
        assert!(
            err.to_string().contains("DATABASE_URL"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn from_env_map_fails_on_invalid_heartbeat_secs() {
        for bad in ["0", "abc"] {
            let err = WorkerConfig::from_env_map(lookup(&[
                (
                    "DATABASE_URL",
                    "postgres://user:pass@127.0.0.1:5432/atrivona",
                ),
                ("REDIS_URL", "redis://127.0.0.1:6379"),
                ("WORKER_HEARTBEAT_SECS", bad),
            ]))
            .expect_err("invalid WORKER_HEARTBEAT_SECS should fail");
            assert!(
                err.to_string().contains("WORKER_HEARTBEAT_SECS"),
                "unexpected error for {bad:?}: {err}"
            );
        }
    }

    #[test]
    fn from_env_map_fails_on_empty_or_unknown_app_env() {
        for bad_env in ["", "unknown"] {
            let err = WorkerConfig::from_env_map(lookup(&[
                ("APP_ENV", bad_env),
                (
                    "DATABASE_URL",
                    "postgres://user:pass@127.0.0.1:5432/atrivona",
                ),
                ("REDIS_URL", "redis://127.0.0.1:6379"),
            ]))
            .expect_err("invalid APP_ENV should fail");
            assert!(
                err.to_string().contains("APP_ENV"),
                "unexpected error for {bad_env:?}: {err}"
            );
        }
    }

    #[test]
    fn from_env_map_parses_valid_worker_config() {
        let cfg = WorkerConfig::from_env_map(lookup(&[
            ("APP_ENV", "production"),
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
            ("WORKER_HEARTBEAT_SECS", "15"),
        ]))
        .expect("valid worker config should parse");

        assert_eq!(cfg.app_env, AppEnv::Production);
        assert_eq!(
            cfg.database_url,
            "postgres://user:pass@127.0.0.1:5432/atrivona"
        );
        assert_eq!(cfg.redis_url, "redis://127.0.0.1:6379");
        assert_eq!(cfg.heartbeat_secs, 15);
    }

    #[test]
    fn from_env_map_fails_on_whitespace_urls() {
        let pg_err = WorkerConfig::from_env_map(lookup(&[
            ("DATABASE_URL", "   "),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
        ]))
        .expect_err("whitespace DATABASE_URL should fail");
        assert!(pg_err.to_string().contains("DATABASE_URL"));

        let redis_err = WorkerConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "   "),
        ]))
        .expect_err("whitespace REDIS_URL should fail");
        assert!(redis_err.to_string().contains("REDIS_URL"));
    }

    #[test]
    fn from_env_map_uses_defaults_when_optional_vars_missing() {
        let cfg = WorkerConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
        ]))
        .expect("defaults should apply");

        assert_eq!(cfg.app_env, AppEnv::Local);
        assert_eq!(cfg.heartbeat_secs, 30);
    }
}
