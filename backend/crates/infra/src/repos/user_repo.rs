use app::auth::{AuthServiceError, UserRecord, UserRepo};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::auth::{Role, UserId};
use sqlx::{FromRow, PgPool};
use std::str::FromStr;
use uuid::Uuid;

#[derive(Debug, FromRow)]
struct UserRow {
    id: Uuid,
    email: String,
    name: String,
    password_hash: String,
    role: String,
    is_active: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<UserRow> for UserRecord {
    type Error = AuthServiceError;

    fn try_from(row: UserRow) -> Result<Self, Self::Error> {
        let role = Role::from_str(&row.role).map_err(|_| {
            AuthServiceError::Internal(format!("invalid role value in users table: {}", row.role))
        })?;
        Ok(Self {
            id: UserId(row.id),
            email: row.email,
            name: row.name,
            password_hash: row.password_hash,
            role,
            is_active: row.is_active,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

#[derive(Clone)]
pub struct PgUserRepo {
    pool: PgPool,
}

impl PgUserRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn insert_if_absent(
        &self,
        email: &str,
        name: &str,
        password_hash: &str,
        role: Role,
    ) -> Result<bool, AuthServiceError> {
        let normalized_email = email.trim().to_ascii_lowercase();
        let result = sqlx::query(
            "INSERT INTO users (id, email, name, password_hash, role, is_active) \
             VALUES ($1, $2, $3, $4, $5, TRUE) \
             ON CONFLICT (lower(email)) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(normalized_email)
        .bind(name.trim())
        .bind(password_hash)
        .bind(role.to_string())
        .execute(&self.pool)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error inserting user: {err}"))
        })?;

        Ok(result.rows_affected() == 1)
    }
}

#[async_trait]
impl UserRepo for PgUserRepo {
    async fn find_by_email(
        &self,
        email_lower: &str,
    ) -> Result<Option<UserRecord>, AuthServiceError> {
        let row: Option<UserRow> = sqlx::query_as(
            "SELECT id, email, name, password_hash, role, is_active, created_at, updated_at \
             FROM users WHERE lower(email) = lower($1)",
        )
        .bind(email_lower)
        .fetch_optional(&self.pool)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error finding user by email: {err}"))
        })?;

        row.map(UserRecord::try_from).transpose()
    }

    async fn find_by_id(&self, user_id: UserId) -> Result<Option<UserRecord>, AuthServiceError> {
        let row: Option<UserRow> = sqlx::query_as(
            "SELECT id, email, name, password_hash, role, is_active, created_at, updated_at \
             FROM users WHERE id = $1",
        )
        .bind(user_id.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error finding user by id: {err}"))
        })?;

        row.map(UserRecord::try_from).transpose()
    }
}
