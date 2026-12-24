use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use domain::auth::{Actor, AuthError, Role, UserId};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use thiserror::Error;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AuthServiceError {
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error("internal authentication error: {0}")]
    Internal(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserRecord {
    pub id: UserId,
    pub email: String,
    pub name: String,
    pub password_hash: String,
    pub role: Role,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserProfile {
    pub id: UserId,
    pub email: String,
    pub name: String,
    pub role: Role,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<UserRecord> for UserProfile {
    fn from(record: UserRecord) -> Self {
        Self {
            id: record.id,
            email: record.email,
            name: record.name,
            role: record.role,
            is_active: record.is_active,
            created_at: record.created_at,
            updated_at: record.updated_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub access_expires_in_secs: u64,
    pub refresh_expires_in_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshTokenRecord {
    pub id: Uuid,
    pub user_id: UserId,
    pub family_id: Uuid,
    pub token_hash: String,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub replaced_by_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRefreshToken {
    pub id: Uuid,
    pub user_id: UserId,
    pub family_id: Uuid,
    pub token_hash: String,
    pub expires_at: DateTime<Utc>,
}

#[async_trait]
pub trait PasswordHasher: Send + Sync {
    async fn hash_password(&self, password: &str) -> Result<String, AuthServiceError>;
    async fn verify_password(
        &self,
        password: &str,
        password_hash: &str,
    ) -> Result<bool, AuthServiceError>;
}

pub trait TokenIssuer: Send + Sync {
    fn issue_access_token(&self, actor: &Actor) -> Result<String, AuthServiceError>;
    fn verify_access_token(&self, token: &str) -> Result<Actor, AuthServiceError>;
    fn generate_refresh_token(&self) -> String;
    fn hash_refresh_token(&self, raw_token: &str) -> String;
    fn access_ttl_secs(&self) -> u64;
    fn refresh_ttl_secs(&self) -> u64;
}

#[async_trait]
pub trait UserRepo: Send + Sync {
    async fn find_by_email(
        &self,
        email_lower: &str,
    ) -> Result<Option<UserRecord>, AuthServiceError>;
    async fn find_by_id(&self, user_id: UserId) -> Result<Option<UserRecord>, AuthServiceError>;
}

#[async_trait]
pub trait RefreshTokenRepo: Send + Sync {
    async fn insert(&self, token: NewRefreshToken) -> Result<(), AuthServiceError>;
    async fn find_by_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<RefreshTokenRecord>, AuthServiceError>;
    async fn rotate(
        &self,
        old_token_id: Uuid,
        replacement: NewRefreshToken,
    ) -> Result<bool, AuthServiceError>;
    async fn revoke_token(&self, token_id: Uuid) -> Result<(), AuthServiceError>;
    async fn revoke_family(&self, family_id: Uuid) -> Result<(), AuthServiceError>;
    async fn revoke_all_for_user(&self, user_id: UserId) -> Result<(), AuthServiceError>;
}

#[derive(Clone)]
pub struct AuthService {
    user_repo: Arc<dyn UserRepo>,
    refresh_token_repo: Arc<dyn RefreshTokenRepo>,
    password_hasher: Arc<dyn PasswordHasher>,
    token_issuer: Arc<dyn TokenIssuer>,
}

impl AuthService {
    pub fn new(
        user_repo: Arc<dyn UserRepo>,
        refresh_token_repo: Arc<dyn RefreshTokenRepo>,
        password_hasher: Arc<dyn PasswordHasher>,
        token_issuer: Arc<dyn TokenIssuer>,
    ) -> Self {
        Self {
            user_repo,
            refresh_token_repo,
            password_hasher,
            token_issuer,
        }
    }

    pub async fn login(
        &self,
        email: &str,
        password: &str,
    ) -> Result<(UserProfile, AuthTokens), AuthServiceError> {
        let email_lower = email.trim().to_ascii_lowercase();
        if email_lower.is_empty() || password.is_empty() {
            return Err(AuthError::InvalidCredentials.into());
        }

        let user = self
            .user_repo
            .find_by_email(&email_lower)
            .await?
            .ok_or(AuthError::InvalidCredentials)?;

        let valid = self
            .password_hasher
            .verify_password(password, &user.password_hash)
            .await?;
        if !valid {
            return Err(AuthError::InvalidCredentials.into());
        }

        if !user.is_active {
            return Err(AuthError::InactiveUser.into());
        }

        let (tokens, new_refresh) = self.build_tokens(&user, Uuid::new_v4())?;
        self.refresh_token_repo.insert(new_refresh).await?;

        Ok((UserProfile::from(user), tokens))
    }

    pub async fn refresh(
        &self,
        raw_refresh_token: &str,
    ) -> Result<(UserProfile, AuthTokens), AuthServiceError> {
        if raw_refresh_token.trim().is_empty() {
            return Err(AuthError::TokenInvalid.into());
        }

        let token_hash = self.token_issuer.hash_refresh_token(raw_refresh_token);
        let record = self
            .refresh_token_repo
            .find_by_hash(&token_hash)
            .await?
            .ok_or(AuthError::TokenInvalid)?;

        if record.revoked_at.is_some() {
            self.refresh_token_repo
                .revoke_family(record.family_id)
                .await?;
            return Err(AuthError::TokenReused.into());
        }

        if record.expires_at <= Utc::now() {
            return Err(AuthError::TokenExpired.into());
        }

        let user = self
            .user_repo
            .find_by_id(record.user_id)
            .await?
            .ok_or(AuthError::TokenInvalid)?;

        if !user.is_active {
            self.refresh_token_repo.revoke_all_for_user(user.id).await?;
            return Err(AuthError::InactiveUser.into());
        }

        let (tokens, replacement) = self.build_tokens(&user, record.family_id)?;
        let rotated = self
            .refresh_token_repo
            .rotate(record.id, replacement)
            .await?;
        if !rotated {
            self.refresh_token_repo
                .revoke_family(record.family_id)
                .await?;
            return Err(AuthError::TokenReused.into());
        }

        Ok((UserProfile::from(user), tokens))
    }

    pub async fn logout(&self, raw_refresh_token: &str) -> Result<(), AuthServiceError> {
        if raw_refresh_token.trim().is_empty() {
            return Ok(());
        }

        let token_hash = self.token_issuer.hash_refresh_token(raw_refresh_token);
        let Some(record) = self.refresh_token_repo.find_by_hash(&token_hash).await? else {
            return Ok(());
        };
        if record.revoked_at.is_some() {
            return Ok(());
        }

        self.refresh_token_repo.revoke_token(record.id).await
    }

    pub async fn me(&self, user_id: UserId) -> Result<UserProfile, AuthServiceError> {
        let user = self
            .user_repo
            .find_by_id(user_id)
            .await?
            .ok_or(AuthError::TokenInvalid)?;
        if !user.is_active {
            return Err(AuthError::InactiveUser.into());
        }
        Ok(UserProfile::from(user))
    }

    fn build_tokens(
        &self,
        user: &UserRecord,
        family_id: Uuid,
    ) -> Result<(AuthTokens, NewRefreshToken), AuthServiceError> {
        let actor = Actor {
            user_id: user.id,
            email: user.email.clone(),
            role: user.role,
        };
        let access_token = self.token_issuer.issue_access_token(&actor)?;
        let refresh_token = self.token_issuer.generate_refresh_token();
        let token_hash = self.token_issuer.hash_refresh_token(&refresh_token);
        let access_ttl = self.token_issuer.access_ttl_secs();
        let refresh_ttl = self.token_issuer.refresh_ttl_secs();
        let refresh_ttl_i64 = i64::try_from(refresh_ttl).map_err(|_| {
            AuthServiceError::Internal("refresh token TTL exceeds supported range".to_string())
        })?;
        let expires_at = Utc::now() + Duration::seconds(refresh_ttl_i64);

        Ok((
            AuthTokens {
                access_token,
                refresh_token,
                access_expires_in_secs: access_ttl,
                refresh_expires_in_secs: refresh_ttl,
            },
            NewRefreshToken {
                id: Uuid::new_v4(),
                user_id: user.id,
                family_id,
                token_hash,
                expires_at,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use chrono::{DateTime, Duration, Utc};
    use domain::auth::{Actor, AuthError, Role, UserId};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    #[derive(Default)]
    struct FakeUserRepo {
        users: Mutex<HashMap<UserId, UserRecord>>,
    }

    impl FakeUserRepo {
        fn insert_user(&self, user: UserRecord) {
            self.users.lock().unwrap().insert(user.id, user);
        }
    }

    #[async_trait]
    impl UserRepo for FakeUserRepo {
        async fn find_by_email(
            &self,
            email_lower: &str,
        ) -> Result<Option<UserRecord>, AuthServiceError> {
            let users = self.users.lock().unwrap();
            Ok(users
                .values()
                .find(|u| u.email.to_ascii_lowercase() == email_lower)
                .cloned())
        }

        async fn find_by_id(
            &self,
            user_id: UserId,
        ) -> Result<Option<UserRecord>, AuthServiceError> {
            Ok(self.users.lock().unwrap().get(&user_id).cloned())
        }
    }

    #[derive(Default)]
    struct FakeRefreshTokenRepo {
        tokens: Mutex<HashMap<Uuid, RefreshTokenRecord>>,
    }

    impl FakeRefreshTokenRepo {
        fn all(&self) -> Vec<RefreshTokenRecord> {
            self.tokens.lock().unwrap().values().cloned().collect()
        }

        fn find_raw_hash(&self, hash: &str) -> Option<RefreshTokenRecord> {
            self.tokens
                .lock()
                .unwrap()
                .values()
                .find(|t| t.token_hash == hash)
                .cloned()
        }
    }

    #[async_trait]
    impl RefreshTokenRepo for FakeRefreshTokenRepo {
        async fn insert(&self, token: NewRefreshToken) -> Result<(), AuthServiceError> {
            let record = RefreshTokenRecord {
                id: token.id,
                user_id: token.user_id,
                family_id: token.family_id,
                token_hash: token.token_hash,
                expires_at: token.expires_at,
                revoked_at: None,
                replaced_by_id: None,
                created_at: Utc::now(),
            };
            self.tokens.lock().unwrap().insert(record.id, record);
            Ok(())
        }

        async fn find_by_hash(
            &self,
            token_hash: &str,
        ) -> Result<Option<RefreshTokenRecord>, AuthServiceError> {
            Ok(self.find_raw_hash(token_hash))
        }

        async fn rotate(
            &self,
            old_token_id: Uuid,
            replacement: NewRefreshToken,
        ) -> Result<bool, AuthServiceError> {
            let mut tokens = self.tokens.lock().unwrap();
            let Some(old) = tokens.get_mut(&old_token_id) else {
                return Ok(false);
            };
            if old.revoked_at.is_some() {
                return Ok(false);
            }
            old.revoked_at = Some(Utc::now());
            old.replaced_by_id = Some(replacement.id);
            tokens.insert(
                replacement.id,
                RefreshTokenRecord {
                    id: replacement.id,
                    user_id: replacement.user_id,
                    family_id: replacement.family_id,
                    token_hash: replacement.token_hash,
                    expires_at: replacement.expires_at,
                    revoked_at: None,
                    replaced_by_id: None,
                    created_at: Utc::now(),
                },
            );
            Ok(true)
        }

        async fn revoke_token(&self, token_id: Uuid) -> Result<(), AuthServiceError> {
            if let Some(record) = self.tokens.lock().unwrap().get_mut(&token_id) {
                if record.revoked_at.is_none() {
                    record.revoked_at = Some(Utc::now());
                }
            }
            Ok(())
        }

        async fn revoke_family(&self, family_id: Uuid) -> Result<(), AuthServiceError> {
            let now = Utc::now();
            for record in self.tokens.lock().unwrap().values_mut() {
                if record.family_id == family_id && record.revoked_at.is_none() {
                    record.revoked_at = Some(now);
                }
            }
            Ok(())
        }

        async fn revoke_all_for_user(&self, user_id: UserId) -> Result<(), AuthServiceError> {
            let now = Utc::now();
            for record in self.tokens.lock().unwrap().values_mut() {
                if record.user_id == user_id && record.revoked_at.is_none() {
                    record.revoked_at = Some(now);
                }
            }
            Ok(())
        }
    }

    struct FakeHasher;

    #[async_trait]
    impl PasswordHasher for FakeHasher {
        async fn hash_password(&self, password: &str) -> Result<String, AuthServiceError> {
            Ok(format!("hashed:{password}"))
        }

        async fn verify_password(
            &self,
            password: &str,
            password_hash: &str,
        ) -> Result<bool, AuthServiceError> {
            Ok(password_hash == format!("hashed:{password}"))
        }
    }

    #[derive(Default)]
    struct FakeIssuer {
        counter: Mutex<u64>,
    }

    impl TokenIssuer for FakeIssuer {
        fn issue_access_token(&self, actor: &Actor) -> Result<String, AuthServiceError> {
            Ok(format!("access:{}", actor.user_id.0))
        }

        fn verify_access_token(&self, token: &str) -> Result<Actor, AuthServiceError> {
            let raw_id = token
                .strip_prefix("access:")
                .ok_or(AuthError::TokenInvalid)?;
            let id = Uuid::parse_str(raw_id).map_err(|_| AuthError::TokenInvalid)?;
            Ok(Actor {
                user_id: UserId(id),
                email: "admin@atrivona.local".to_string(),
                role: Role::Admin,
            })
        }

        fn generate_refresh_token(&self) -> String {
            let mut counter = self.counter.lock().unwrap();
            *counter += 1;
            format!("refresh-{}", *counter)
        }

        fn hash_refresh_token(&self, raw_token: &str) -> String {
            format!("sha256:{raw_token}")
        }

        fn access_ttl_secs(&self) -> u64 {
            900
        }

        fn refresh_ttl_secs(&self) -> u64 {
            604_800
        }
    }

    fn make_user(email: &str, password: &str, is_active: bool) -> UserRecord {
        let now: DateTime<Utc> = Utc::now();
        UserRecord {
            id: UserId(Uuid::new_v4()),
            email: email.to_string(),
            name: "Admin User".to_string(),
            password_hash: format!("hashed:{password}"),
            role: Role::Admin,
            is_active,
            created_at: now,
            updated_at: now,
        }
    }

    fn make_service(
        user_repo: Arc<FakeUserRepo>,
        refresh_repo: Arc<FakeRefreshTokenRepo>,
    ) -> AuthService {
        AuthService::new(
            user_repo,
            refresh_repo,
            Arc::new(FakeHasher),
            Arc::new(FakeIssuer::default()),
        )
    }

    #[tokio::test]
    async fn login_succeeds_for_active_user_and_lowercases_email() {
        let users = Arc::new(FakeUserRepo::default());
        let refreshes = Arc::new(FakeRefreshTokenRepo::default());
        let user = make_user("admin@atrivona.local", "secret123", true);
        users.insert_user(user.clone());
        let service = make_service(users, refreshes.clone());

        let (profile, tokens) = service
            .login("  Admin@Atrivona.Local  ", "secret123")
            .await
            .expect("login should succeed");

        assert_eq!(profile.id, user.id);
        assert_eq!(profile.email, "admin@atrivona.local");
        assert_eq!(profile.role, Role::Admin);
        assert_eq!(tokens.access_expires_in_secs, 900);
        assert_eq!(tokens.refresh_expires_in_secs, 604_800);
        let stored = refreshes.all();
        assert_eq!(stored.len(), 1);
        assert_eq!(
            stored[0].token_hash,
            format!("sha256:{}", tokens.refresh_token)
        );
    }

    #[tokio::test]
    async fn login_rejects_wrong_password_with_invalid_credentials() {
        let users = Arc::new(FakeUserRepo::default());
        let refreshes = Arc::new(FakeRefreshTokenRepo::default());
        users.insert_user(make_user("admin@atrivona.local", "secret123", true));
        let service = make_service(users, refreshes.clone());

        let err = service
            .login("admin@atrivona.local", "wrong")
            .await
            .expect_err("wrong password must fail");

        assert_eq!(err, AuthServiceError::Auth(AuthError::InvalidCredentials));
        assert!(refreshes.all().is_empty());
    }

    #[tokio::test]
    async fn login_rejects_inactive_user_with_inactive_user() {
        let users = Arc::new(FakeUserRepo::default());
        let refreshes = Arc::new(FakeRefreshTokenRepo::default());
        users.insert_user(make_user("inactive@atrivona.local", "secret123", false));
        let service = make_service(users, refreshes.clone());

        let err = service
            .login("inactive@atrivona.local", "secret123")
            .await
            .expect_err("inactive user must fail");

        assert_eq!(err, AuthServiceError::Auth(AuthError::InactiveUser));
        assert!(refreshes.all().is_empty());
    }

    #[tokio::test]
    async fn refresh_rotates_token_in_same_family_and_marks_old_revoked() {
        let users = Arc::new(FakeUserRepo::default());
        let refreshes = Arc::new(FakeRefreshTokenRepo::default());
        users.insert_user(make_user("admin@atrivona.local", "secret123", true));
        let service = make_service(users, refreshes.clone());

        let (_, initial) = service
            .login("admin@atrivona.local", "secret123")
            .await
            .unwrap();
        let initial_record = refreshes
            .find_raw_hash(&format!("sha256:{}", initial.refresh_token))
            .unwrap();

        let (_, rotated) = service.refresh(&initial.refresh_token).await.unwrap();
        assert_ne!(rotated.refresh_token, initial.refresh_token);

        let old_after = refreshes
            .find_raw_hash(&format!("sha256:{}", initial.refresh_token))
            .unwrap();
        let new_after = refreshes
            .find_raw_hash(&format!("sha256:{}", rotated.refresh_token))
            .unwrap();

        assert!(old_after.revoked_at.is_some());
        assert_eq!(old_after.replaced_by_id, Some(new_after.id));
        assert_eq!(new_after.family_id, initial_record.family_id);
        assert!(new_after.revoked_at.is_none());
    }

    #[tokio::test]
    async fn reusing_revoked_refresh_token_revokes_entire_family_and_returns_token_reused() {
        let users = Arc::new(FakeUserRepo::default());
        let refreshes = Arc::new(FakeRefreshTokenRepo::default());
        users.insert_user(make_user("admin@atrivona.local", "secret123", true));
        let service = make_service(users, refreshes.clone());

        let (_, initial) = service
            .login("admin@atrivona.local", "secret123")
            .await
            .unwrap();
        let (_, rotated) = service.refresh(&initial.refresh_token).await.unwrap();

        let err = service
            .refresh(&initial.refresh_token)
            .await
            .expect_err("replayed refresh token must fail");

        assert_eq!(err, AuthServiceError::Auth(AuthError::TokenReused));
        let rotated_after = refreshes
            .find_raw_hash(&format!("sha256:{}", rotated.refresh_token))
            .unwrap();
        assert!(
            rotated_after.revoked_at.is_some(),
            "entire refresh family must be revoked on reuse"
        );
    }

    #[tokio::test]
    async fn refresh_rejects_expired_token_with_token_expired() {
        let users = Arc::new(FakeUserRepo::default());
        let refreshes = Arc::new(FakeRefreshTokenRepo::default());
        let user = make_user("admin@atrivona.local", "secret123", true);
        users.insert_user(user.clone());
        refreshes
            .insert(NewRefreshToken {
                id: Uuid::new_v4(),
                user_id: user.id,
                family_id: Uuid::new_v4(),
                token_hash: "sha256:expired-token".to_string(),
                expires_at: Utc::now() - Duration::seconds(5),
            })
            .await
            .unwrap();
        let service = make_service(users, refreshes);

        let err = service
            .refresh("expired-token")
            .await
            .expect_err("expired refresh token must fail");

        assert_eq!(err, AuthServiceError::Auth(AuthError::TokenExpired));
    }

    #[tokio::test]
    async fn logout_revokes_presented_token_idempotently() {
        let users = Arc::new(FakeUserRepo::default());
        let refreshes = Arc::new(FakeRefreshTokenRepo::default());
        users.insert_user(make_user("admin@atrivona.local", "secret123", true));
        let service = make_service(users, refreshes.clone());

        let (_, tokens) = service
            .login("admin@atrivona.local", "secret123")
            .await
            .unwrap();

        service.logout(&tokens.refresh_token).await.unwrap();
        service.logout(&tokens.refresh_token).await.unwrap();
        service.logout("non-existent-token").await.unwrap();

        let stored = refreshes
            .find_raw_hash(&format!("sha256:{}", tokens.refresh_token))
            .unwrap();
        assert!(stored.revoked_at.is_some());
    }

    #[tokio::test]
    async fn me_returns_active_user_profile_and_rejects_inactive_user() {
        let users = Arc::new(FakeUserRepo::default());
        let refreshes = Arc::new(FakeRefreshTokenRepo::default());
        let active = make_user("admin@atrivona.local", "secret123", true);
        let inactive = make_user("disabled@atrivona.local", "secret123", false);
        users.insert_user(active.clone());
        users.insert_user(inactive.clone());
        let service = make_service(users, refreshes);

        let profile = service.me(active.id).await.unwrap();
        assert_eq!(profile.id, active.id);
        assert_eq!(profile.email, active.email);

        let err = service
            .me(inactive.id)
            .await
            .expect_err("inactive user must be rejected");
        assert_eq!(err, AuthServiceError::Auth(AuthError::InactiveUser));
    }
}
