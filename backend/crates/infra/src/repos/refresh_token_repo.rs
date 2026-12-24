use app::auth::{AuthServiceError, NewRefreshToken, RefreshTokenRecord, RefreshTokenRepo};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::auth::UserId;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, FromRow)]
struct RefreshTokenRow {
    id: Uuid,
    user_id: Uuid,
    family_id: Uuid,
    token_hash: String,
    expires_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
    replaced_by_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

impl From<RefreshTokenRow> for RefreshTokenRecord {
    fn from(row: RefreshTokenRow) -> Self {
        Self {
            id: row.id,
            user_id: UserId(row.user_id),
            family_id: row.family_id,
            token_hash: row.token_hash,
            expires_at: row.expires_at,
            revoked_at: row.revoked_at,
            replaced_by_id: row.replaced_by_id,
            created_at: row.created_at,
        }
    }
}

#[derive(Clone)]
pub struct PgRefreshTokenRepo {
    pool: PgPool,
}

impl PgRefreshTokenRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RefreshTokenRepo for PgRefreshTokenRepo {
    async fn insert(&self, token: NewRefreshToken) -> Result<(), AuthServiceError> {
        sqlx::query(
            "INSERT INTO refresh_tokens (id, user_id, family_id, token_hash, expires_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(token.id)
        .bind(token.user_id.0)
        .bind(token.family_id)
        .bind(token.token_hash)
        .bind(token.expires_at)
        .execute(&self.pool)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error inserting refresh token: {err}"))
        })?;
        Ok(())
    }

    async fn find_by_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<RefreshTokenRecord>, AuthServiceError> {
        let row: Option<RefreshTokenRow> = sqlx::query_as(
            "SELECT id, user_id, family_id, token_hash, expires_at, revoked_at, replaced_by_id, created_at \
             FROM refresh_tokens WHERE token_hash = $1",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error finding refresh token: {err}"))
        })?;

        Ok(row.map(RefreshTokenRecord::from))
    }

    async fn rotate(
        &self,
        old_token_id: Uuid,
        replacement: NewRefreshToken,
    ) -> Result<bool, AuthServiceError> {
        let mut tx = self.pool.begin().await.map_err(|err| {
            AuthServiceError::Internal(format!("database error starting transaction: {err}"))
        })?;

        // Insert replacement first so replaced_by_id foreign key is satisfied.
        sqlx::query(
            "INSERT INTO refresh_tokens (id, user_id, family_id, token_hash, expires_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(replacement.id)
        .bind(replacement.user_id.0)
        .bind(replacement.family_id)
        .bind(replacement.token_hash)
        .bind(replacement.expires_at)
        .execute(&mut *tx)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error inserting replacement token: {err}"))
        })?;

        let update_result = sqlx::query(
            "UPDATE refresh_tokens \
             SET revoked_at = now(), replaced_by_id = $1 \
             WHERE id = $2 AND revoked_at IS NULL",
        )
        .bind(replacement.id)
        .bind(old_token_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error rotating refresh token: {err}"))
        })?;

        if update_result.rows_affected() == 1 {
            tx.commit().await.map_err(|err| {
                AuthServiceError::Internal(format!(
                    "database error committing refresh rotation: {err}"
                ))
            })?;
            Ok(true)
        } else {
            tx.rollback().await.map_err(|err| {
                AuthServiceError::Internal(format!(
                    "database error rolling back refresh rotation: {err}"
                ))
            })?;
            Ok(false)
        }
    }

    async fn revoke_token(&self, token_id: Uuid) -> Result<(), AuthServiceError> {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(token_id)
        .execute(&self.pool)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error revoking refresh token: {err}"))
        })?;
        Ok(())
    }

    async fn revoke_family(&self, family_id: Uuid) -> Result<(), AuthServiceError> {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = now() \
             WHERE family_id = $1 AND revoked_at IS NULL",
        )
        .bind(family_id)
        .execute(&self.pool)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error revoking token family: {err}"))
        })?;
        Ok(())
    }

    async fn revoke_all_for_user(&self, user_id: UserId) -> Result<(), AuthServiceError> {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = now() \
             WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id.0)
        .execute(&self.pool)
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("database error revoking user tokens: {err}"))
        })?;
        Ok(())
    }
}
