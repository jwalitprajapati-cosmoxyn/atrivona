use app::auth::PasswordHasher;
use domain::auth::Role;
use infra::config::{required_non_empty, AppEnv, ConfigError};
use infra::repos::PgUserRepo;
use infra::security::Argon2PasswordHasher;
use sqlx::postgres::PgPoolOptions;
use std::fmt;
use std::process::ExitCode;

const MIN_PASSWORD_LEN: usize = 8;

#[derive(Clone, PartialEq, Eq)]
pub struct SeedAdminConfig {
    pub app_env: AppEnv,
    pub database_url: String,
    pub email: String,
    pub password: String,
    pub name: String,
}

impl fmt::Debug for SeedAdminConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SeedAdminConfig")
            .field("app_env", &self.app_env)
            .field("database_url", &self.database_url)
            .field("email", &self.email)
            .field("password", &"[REDACTED]")
            .field("name", &self.name)
            .finish()
    }
}

impl SeedAdminConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_map(|key| std::env::var(key).ok())
    }

    pub fn from_env_map(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let raw_app_env = required_non_empty(&get, "APP_ENV")?;
        let app_env = AppEnv::parse(Some(raw_app_env))?;
        if app_env != AppEnv::Local {
            return Err(ConfigError::Invalid {
                name: "APP_ENV",
                reason: "seed-admin is allowed only when APP_ENV=local".to_string(),
            });
        }

        let database_url = required_non_empty(&get, "DATABASE_URL")?;
        let email = required_non_empty(&get, "SEED_ADMIN_EMAIL")?;
        let name = required_non_empty(&get, "SEED_ADMIN_NAME")?;

        let raw_password =
            get("SEED_ADMIN_PASSWORD").ok_or(ConfigError::Missing("SEED_ADMIN_PASSWORD"))?;
        if raw_password.trim().is_empty() {
            return Err(ConfigError::Invalid {
                name: "SEED_ADMIN_PASSWORD",
                reason: "value must not be empty".to_string(),
            });
        }
        if raw_password.chars().count() < MIN_PASSWORD_LEN {
            return Err(ConfigError::Invalid {
                name: "SEED_ADMIN_PASSWORD",
                reason: format!("password must be at least {MIN_PASSWORD_LEN} characters"),
            });
        }

        Ok(Self {
            app_env,
            database_url,
            email: email.to_ascii_lowercase(),
            password: raw_password,
            name,
        })
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let _ = dotenvy::dotenv();
    let cfg = SeedAdminConfig::from_env()?;

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&cfg.database_url)
        .await?;

    sqlx::migrate!("../../migrations").run(&pool).await?;

    let password_hash = Argon2PasswordHasher.hash_password(&cfg.password).await?;
    let user_repo = PgUserRepo::new(pool);
    let created = user_repo
        .insert_if_absent(&cfg.email, &cfg.name, &password_hash, Role::Admin)
        .await?;

    if created {
        println!("seed-admin: created admin user {}", cfg.email);
    } else {
        println!("seed-admin: admin user {} already exists", cfg.email);
    }

    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    if let Err(err) = run().await {
        eprintln!("seed-admin failed: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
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
    fn refuses_non_local_app_env() {
        for env in ["staging", "production"] {
            let err = SeedAdminConfig::from_env_map(lookup(&[
                ("APP_ENV", env),
                (
                    "DATABASE_URL",
                    "postgres://atrivona:atrivona_local@127.0.0.1:5432/atrivona",
                ),
                ("SEED_ADMIN_EMAIL", "admin@atrivona.local"),
                ("SEED_ADMIN_PASSWORD", "supersecret"),
                ("SEED_ADMIN_NAME", "Admin User"),
            ]))
            .expect_err("non-local APP_ENV must be refused");
            assert!(err.to_string().contains("local"));
        }
    }

    #[test]
    fn requires_all_seed_admin_env_vars() {
        let base = [
            ("APP_ENV", "local"),
            (
                "DATABASE_URL",
                "postgres://atrivona:atrivona_local@127.0.0.1:5432/atrivona",
            ),
            ("SEED_ADMIN_EMAIL", "admin@atrivona.local"),
            ("SEED_ADMIN_PASSWORD", "supersecret"),
            ("SEED_ADMIN_NAME", "Admin User"),
        ];

        for omit in [
            "APP_ENV",
            "DATABASE_URL",
            "SEED_ADMIN_EMAIL",
            "SEED_ADMIN_PASSWORD",
            "SEED_ADMIN_NAME",
        ] {
            let filtered: Vec<_> = base.iter().copied().filter(|(k, _)| *k != omit).collect();
            let err = SeedAdminConfig::from_env_map(lookup(&filtered))
                .expect_err("missing env var must fail");
            assert!(
                err.to_string().contains(omit),
                "expected error mentioning {omit}, got: {err}"
            );
        }

        let short_err = SeedAdminConfig::from_env_map(lookup(&[
            ("APP_ENV", "local"),
            (
                "DATABASE_URL",
                "postgres://atrivona:atrivona_local@127.0.0.1:5432/atrivona",
            ),
            ("SEED_ADMIN_EMAIL", "admin@atrivona.local"),
            ("SEED_ADMIN_PASSWORD", "short"),
            ("SEED_ADMIN_NAME", "Admin User"),
        ]))
        .expect_err("short password must fail");
        assert!(short_err.to_string().contains("SEED_ADMIN_PASSWORD"));
        assert!(!short_err.to_string().contains("short"));
    }

    #[test]
    fn debug_redacts_password() {
        let cfg = SeedAdminConfig::from_env_map(lookup(&[
            ("APP_ENV", "local"),
            (
                "DATABASE_URL",
                "postgres://atrivona:atrivona_local@127.0.0.1:5432/atrivona",
            ),
            ("SEED_ADMIN_EMAIL", "admin@atrivona.local"),
            ("SEED_ADMIN_PASSWORD", "do-not-leak-me"),
            ("SEED_ADMIN_NAME", "Admin User"),
        ]))
        .expect("valid config should parse");

        let rendered = format!("{cfg:?}");
        assert!(rendered.contains("[REDACTED]"));
        assert!(!rendered.contains("do-not-leak-me"));
    }
}
