use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Local,
    Staging,
    Production,
}

impl AppEnv {
    pub fn parse(raw: Option<String>) -> Result<Self, ConfigError> {
        let Some(value) = raw else {
            return Ok(Self::Local);
        };
        match value.trim().to_ascii_lowercase().as_str() {
            "local" => Ok(Self::Local),
            "staging" => Ok(Self::Staging),
            "production" => Ok(Self::Production),
            _ => Err(ConfigError::Invalid {
                name: "APP_ENV",
                reason: format!("expected one of local, staging, production; got {value:?}"),
            }),
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for environment variable {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

pub fn required_non_empty(
    get: &impl Fn(&str) -> Option<String>,
    name: &'static str,
) -> Result<String, ConfigError> {
    let Some(value) = get(name) else {
        return Err(ConfigError::Missing(name));
    };
    non_empty_value(name, value)
}

pub fn non_empty_value(name: &'static str, value: String) -> Result<String, ConfigError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ConfigError::Invalid {
            name,
            reason: "value must not be empty".to_string(),
        });
    }
    Ok(trimmed.to_string())
}

pub fn optional_bool(
    get: &impl Fn(&str) -> Option<String>,
    name: &'static str,
    default: bool,
) -> Result<bool, ConfigError> {
    let Some(value) = get(name) else {
        return Ok(default);
    };
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => Err(ConfigError::Invalid {
            name,
            reason: format!("expected boolean (true/false, 1/0, yes/no); got {value:?}"),
        }),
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
    fn app_env_parse_handles_defaults_valid_and_invalid_values() {
        assert_eq!(AppEnv::parse(None).expect("default"), AppEnv::Local);
        assert_eq!(
            AppEnv::parse(Some(" local ".to_string())).expect("local"),
            AppEnv::Local
        );
        assert_eq!(
            AppEnv::parse(Some("STAGING".to_string())).expect("staging"),
            AppEnv::Staging
        );
        assert_eq!(
            AppEnv::parse(Some("production".to_string())).expect("production"),
            AppEnv::Production
        );
        for bad in ["", "   ", "dev"] {
            let err = AppEnv::parse(Some(bad.to_string())).expect_err("invalid APP_ENV");
            assert!(
                err.to_string().contains("APP_ENV"),
                "unexpected error for {bad:?}: {err}"
            );
        }
    }

    #[test]
    fn required_non_empty_rejects_missing_and_whitespace() {
        let missing = required_non_empty(&lookup(&[]), "DATABASE_URL")
            .expect_err("missing DATABASE_URL should fail");
        assert!(missing.to_string().contains("DATABASE_URL"));

        let blank = required_non_empty(&lookup(&[("REDIS_URL", "   \t ")]), "REDIS_URL")
            .expect_err("whitespace REDIS_URL should fail");
        assert!(blank.to_string().contains("REDIS_URL"));
        assert!(!blank.to_string().contains('\t'));

        let valid = required_non_empty(
            &lookup(&[("DATABASE_URL", "  postgres://ok  ")]),
            "DATABASE_URL",
        )
        .expect("trimmed value should succeed");
        assert_eq!(valid, "postgres://ok");
    }

    #[test]
    fn optional_bool_parses_known_values_and_rejects_invalid() {
        assert!(
            !optional_bool(&lookup(&[]), "RUN_MIGRATIONS_ON_BOOT", false).expect("default false")
        );
        assert!(optional_bool(&lookup(&[]), "RUN_MIGRATIONS_ON_BOOT", true).expect("default true"));
        for truthy in ["true", "TRUE", "1", " yes "] {
            assert!(
                optional_bool(&lookup(&[("FLAG", truthy)]), "FLAG", false).expect("truthy"),
                "expected true for {truthy:?}"
            );
        }
        for falsy in ["false", "FALSE", "0", " no "] {
            assert!(
                !optional_bool(&lookup(&[("FLAG", falsy)]), "FLAG", true).expect("falsy"),
                "expected false for {falsy:?}"
            );
        }
        let err = optional_bool(&lookup(&[("FLAG", "maybe")]), "FLAG", false)
            .expect_err("invalid bool should fail");
        assert!(err.to_string().contains("FLAG"), "unexpected error: {err}");
    }
}
