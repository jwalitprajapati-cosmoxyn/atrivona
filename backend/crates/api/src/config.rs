use infra::config::{non_empty_value, optional_bool, required_non_empty};
pub use infra::config::{AppEnv, ConfigError};

const DEFAULT_API_HOST: &str = "0.0.0.0";
const DEFAULT_API_PORT: u16 = 8080;
const DEFAULT_RUN_MIGRATIONS_ON_BOOT: bool = false;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub app_env: AppEnv,
    pub database_url: String,
    pub redis_url: String,
    pub api_host: String,
    pub api_port: u16,
    pub run_migrations_on_boot: bool,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_map(|key| std::env::var(key).ok())
    }

    pub fn from_env_map(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let app_env = AppEnv::parse(get("APP_ENV"))?;
        let database_url = required_non_empty(&get, "DATABASE_URL")?;
        let redis_url = required_non_empty(&get, "REDIS_URL")?;
        let api_host = match get("API_HOST") {
            Some(value) => non_empty_value("API_HOST", value)?,
            None => DEFAULT_API_HOST.to_string(),
        };
        let api_port = match get("API_PORT") {
            Some(value) => {
                let parsed = value
                    .trim()
                    .parse::<u16>()
                    .map_err(|err| ConfigError::Invalid {
                        name: "API_PORT",
                        reason: err.to_string(),
                    })?;
                if parsed == 0 {
                    return Err(ConfigError::Invalid {
                        name: "API_PORT",
                        reason: "port must be greater than 0".to_string(),
                    });
                }
                parsed
            }
            None => DEFAULT_API_PORT,
        };
        let run_migrations_on_boot = optional_bool(
            &get,
            "RUN_MIGRATIONS_ON_BOOT",
            DEFAULT_RUN_MIGRATIONS_ON_BOOT,
        )?;

        Ok(Self {
            app_env,
            database_url,
            redis_url,
            api_host,
            api_port,
            run_migrations_on_boot,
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
    fn from_env_map_fails_when_database_url_missing() {
        let err = AppConfig::from_env_map(lookup(&[("REDIS_URL", "redis://127.0.0.1:6379")]))
            .expect_err("missing DATABASE_URL should fail");
        assert!(
            err.to_string().contains("DATABASE_URL"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn from_env_map_fails_when_redis_url_missing() {
        let err = AppConfig::from_env_map(lookup(&[(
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
    fn from_env_map_fails_on_invalid_api_port() {
        let err = AppConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
            ("API_PORT", "not-a-port"),
        ]))
        .expect_err("invalid API_PORT should fail");
        assert!(
            err.to_string().contains("API_PORT"),
            "unexpected error: {err}"
        );

        let err_zero = AppConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
            ("API_PORT", "0"),
        ]))
        .expect_err("zero API_PORT should fail");
        assert!(
            err_zero.to_string().contains("API_PORT"),
            "unexpected error: {err_zero}"
        );
    }

    #[test]
    fn from_env_map_fails_on_empty_or_unknown_app_env() {
        for bad_env in ["", "dev"] {
            let err = AppConfig::from_env_map(lookup(&[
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
    fn from_env_map_fails_on_empty_api_host() {
        let err = AppConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
            ("API_HOST", "   "),
        ]))
        .expect_err("empty API_HOST should fail");
        assert!(
            err.to_string().contains("API_HOST"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn from_env_map_parses_valid_config() {
        let cfg = AppConfig::from_env_map(lookup(&[
            ("APP_ENV", "staging"),
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
            ("API_HOST", "127.0.0.1"),
            ("API_PORT", "9090"),
        ]))
        .expect("valid config should parse");

        assert_eq!(cfg.app_env, AppEnv::Staging);
        assert_eq!(
            cfg.database_url,
            "postgres://user:pass@127.0.0.1:5432/atrivona"
        );
        assert_eq!(cfg.redis_url, "redis://127.0.0.1:6379");
        assert_eq!(cfg.api_host, "127.0.0.1");
        assert_eq!(cfg.api_port, 9090);
    }

    #[test]
    fn from_env_map_fails_on_whitespace_urls() {
        let pg_err = AppConfig::from_env_map(lookup(&[
            ("DATABASE_URL", "   "),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
        ]))
        .expect_err("whitespace DATABASE_URL should fail");
        assert!(pg_err.to_string().contains("DATABASE_URL"));

        let redis_err = AppConfig::from_env_map(lookup(&[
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
    fn from_env_map_parses_and_validates_run_migrations_on_boot() {
        let default_cfg = AppConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
        ]))
        .expect("defaults should apply");
        assert!(!default_cfg.run_migrations_on_boot);

        let true_cfg = AppConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
            ("RUN_MIGRATIONS_ON_BOOT", "true"),
        ]))
        .expect("true should parse");
        assert!(true_cfg.run_migrations_on_boot);

        let false_cfg = AppConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
            ("RUN_MIGRATIONS_ON_BOOT", "false"),
        ]))
        .expect("false should parse");
        assert!(!false_cfg.run_migrations_on_boot);

        let bad_err = AppConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
            ("RUN_MIGRATIONS_ON_BOOT", "maybe"),
        ]))
        .expect_err("invalid RUN_MIGRATIONS_ON_BOOT should fail");
        assert!(
            bad_err.to_string().contains("RUN_MIGRATIONS_ON_BOOT"),
            "unexpected error: {bad_err}"
        );
    }

    #[test]
    fn from_env_map_uses_defaults_when_optional_vars_missing() {
        let cfg = AppConfig::from_env_map(lookup(&[
            (
                "DATABASE_URL",
                "postgres://user:pass@127.0.0.1:5432/atrivona",
            ),
            ("REDIS_URL", "redis://127.0.0.1:6379"),
        ]))
        .expect("defaults should apply");

        assert_eq!(cfg.app_env, AppEnv::Local);
        assert_eq!(cfg.api_host, "0.0.0.0");
        assert_eq!(cfg.api_port, 8080);
    }
}
