use app::auth::{AuthServiceError, PasswordHasher, TokenIssuer};
use argon2::{
    password_hash::{
        rand_core::OsRng, Error as PasswordHashError, PasswordHash, PasswordVerifier, SaltString,
    },
    Algorithm, Argon2, Params, PasswordHasher as _, Version,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::auth::{Actor, AuthError, Role, UserId};
use jsonwebtoken::{
    decode, encode, errors::ErrorKind, Algorithm as JwtAlgorithm, DecodingKey, EncodingKey, Header,
    Validation,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::str::FromStr;
use uuid::Uuid;

const REFRESH_TOKEN_BYTES: usize = 32;

#[derive(Debug, Default, Clone)]
pub struct Argon2PasswordHasher;

fn argon2_instance() -> Argon2<'static> {
    Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::default())
}

#[async_trait]
impl PasswordHasher for Argon2PasswordHasher {
    async fn hash_password(&self, password: &str) -> Result<String, AuthServiceError> {
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || {
            let salt = SaltString::generate(&mut OsRng);
            argon2_instance()
                .hash_password(password.as_bytes(), &salt)
                .map(|hash| hash.to_string())
                .map_err(|err| {
                    AuthServiceError::Internal(format!("password hashing failed: {err}"))
                })
        })
        .await
        .map_err(|err| AuthServiceError::Internal(format!("password hashing task failed: {err}")))?
    }

    async fn verify_password(
        &self,
        password: &str,
        password_hash: &str,
    ) -> Result<bool, AuthServiceError> {
        let password = password.to_owned();
        let password_hash = password_hash.to_owned();
        tokio::task::spawn_blocking(move || {
            let parsed_hash = PasswordHash::new(&password_hash).map_err(|err| {
                AuthServiceError::Internal(format!("invalid password hash: {err}"))
            })?;
            match argon2_instance().verify_password(password.as_bytes(), &parsed_hash) {
                Ok(()) => Ok(true),
                Err(PasswordHashError::Password) => Ok(false),
                Err(err) => Err(AuthServiceError::Internal(format!(
                    "password verification failed: {err}"
                ))),
            }
        })
        .await
        .map_err(|err| {
            AuthServiceError::Internal(format!("password verification task failed: {err}"))
        })?
    }
}

pub fn generate_refresh_token() -> String {
    let mut bytes = [0u8; REFRESH_TOKEN_BYTES];
    rand::fill(&mut bytes);
    hex::encode(bytes)
}

pub fn hash_refresh_token(raw: &str) -> String {
    hex::encode(Sha256::digest(raw.as_bytes()))
}

#[derive(Debug, Serialize, Deserialize)]
struct AccessTokenClaims {
    sub: String,
    email: String,
    role: String,
    iat: i64,
    exp: i64,
}

#[derive(Clone)]
pub struct JwtTokenIssuer {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
    access_ttl_secs: u64,
    refresh_ttl_secs: u64,
}

impl JwtTokenIssuer {
    pub fn new(
        secret: &str,
        access_ttl_secs: u64,
        refresh_ttl_secs: u64,
    ) -> Result<Self, AuthServiceError> {
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            return Err(AuthServiceError::Internal(
                "JWT secret must not be empty".to_string(),
            ));
        }
        if access_ttl_secs == 0 || refresh_ttl_secs == 0 {
            return Err(AuthServiceError::Internal(
                "token TTL values must be greater than zero".to_string(),
            ));
        }
        let secret_bytes = trimmed.as_bytes();
        Ok(Self {
            encoding_key: EncodingKey::from_secret(secret_bytes),
            decoding_key: DecodingKey::from_secret(secret_bytes),
            access_ttl_secs,
            refresh_ttl_secs,
        })
    }

    pub fn issue_access_token_at(
        &self,
        actor: &Actor,
        issued_at: DateTime<Utc>,
    ) -> Result<String, AuthServiceError> {
        let access_ttl_i64 = i64::try_from(self.access_ttl_secs).map_err(|_| {
            AuthServiceError::Internal("access token TTL exceeds supported range".to_string())
        })?;
        let iat = issued_at.timestamp();
        let exp = iat.checked_add(access_ttl_i64).ok_or_else(|| {
            AuthServiceError::Internal("access token expiry timestamp overflow".to_string())
        })?;

        let claims = AccessTokenClaims {
            sub: actor.user_id.0.to_string(),
            email: actor.email.clone(),
            role: actor.role.to_string(),
            iat,
            exp,
        };
        encode(
            &Header::new(JwtAlgorithm::HS256),
            &claims,
            &self.encoding_key,
        )
        .map_err(|err| AuthServiceError::Internal(format!("JWT encode failed: {err}")))
    }
}

impl TokenIssuer for JwtTokenIssuer {
    fn issue_access_token(&self, actor: &Actor) -> Result<String, AuthServiceError> {
        self.issue_access_token_at(actor, Utc::now())
    }

    fn verify_access_token(&self, token: &str) -> Result<Actor, AuthServiceError> {
        let mut validation = Validation::new(JwtAlgorithm::HS256);
        validation.leeway = 0;
        validation.validate_exp = true;

        let token_data = decode::<AccessTokenClaims>(token, &self.decoding_key, &validation)
            .map_err(|err| match err.kind() {
                ErrorKind::ExpiredSignature => AuthServiceError::Auth(AuthError::TokenExpired),
                _ => AuthServiceError::Auth(AuthError::TokenInvalid),
            })?;

        let user_id = Uuid::parse_str(&token_data.claims.sub)
            .map(UserId)
            .map_err(|_| AuthServiceError::Auth(AuthError::TokenInvalid))?;
        let role = Role::from_str(&token_data.claims.role)
            .map_err(|_| AuthServiceError::Auth(AuthError::TokenInvalid))?;

        Ok(Actor {
            user_id,
            email: token_data.claims.email,
            role,
        })
    }

    fn generate_refresh_token(&self) -> String {
        generate_refresh_token()
    }

    fn hash_refresh_token(&self, raw_token: &str) -> String {
        hash_refresh_token(raw_token)
    }

    fn access_ttl_secs(&self) -> u64 {
        self.access_ttl_secs
    }

    fn refresh_ttl_secs(&self) -> u64 {
        self.refresh_ttl_secs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app::auth::{AuthServiceError, PasswordHasher, TokenIssuer};
    use chrono::{Duration, Utc};
    use domain::auth::{Actor, AuthError, Role, UserId};
    use uuid::Uuid;

    #[tokio::test]
    async fn argon2_hash_verifies_correct_password_and_rejects_wrong() {
        let hasher = Argon2PasswordHasher;
        let hash = hasher
            .hash_password("correct horse battery staple")
            .await
            .expect("hashing should succeed");
        assert!(hash.starts_with("$argon2id$"));
        assert!(hasher
            .verify_password("correct horse battery staple", &hash)
            .await
            .expect("verify should succeed"));
        assert!(!hasher
            .verify_password("wrong password", &hash)
            .await
            .expect("verify wrong should succeed with false"));
    }

    #[test]
    fn jwt_roundtrip_preserves_claims_and_rejects_expired_or_tampered_secret() {
        let issuer = JwtTokenIssuer::new("super-secret-signing-key", 900, 604_800)
            .expect("issuer should construct");
        let other = JwtTokenIssuer::new("different-signing-key", 900, 604_800)
            .expect("other issuer should construct");
        let actor = Actor {
            user_id: UserId(Uuid::new_v4()),
            email: "admin@atrivona.local".to_string(),
            role: Role::Admin,
        };

        let token = issuer
            .issue_access_token(&actor)
            .expect("token issue should succeed");
        let decoded = issuer
            .verify_access_token(&token)
            .expect("token verify should succeed");
        assert_eq!(decoded, actor);

        let tampered_err = other
            .verify_access_token(&token)
            .expect_err("different secret must reject token");
        assert_eq!(
            tampered_err,
            AuthServiceError::Auth(AuthError::TokenInvalid)
        );

        let expired_token = issuer
            .issue_access_token_at(&actor, Utc::now() - Duration::seconds(901))
            .expect("expired token issue should succeed");
        let expired_err = issuer
            .verify_access_token(&expired_token)
            .expect_err("expired token must be rejected");
        assert_eq!(expired_err, AuthServiceError::Auth(AuthError::TokenExpired));
    }

    #[test]
    fn refresh_token_generation_and_sha256_hashing_produce_64_char_hex() {
        let raw_a = generate_refresh_token();
        let raw_b = generate_refresh_token();
        assert_eq!(raw_a.len(), 64);
        assert_eq!(raw_b.len(), 64);
        assert_ne!(raw_a, raw_b);
        assert!(raw_a.bytes().all(|b| b.is_ascii_hexdigit()));

        let hash_a = hash_refresh_token(&raw_a);
        let hash_a_repeat = hash_refresh_token(&raw_a);
        assert_eq!(hash_a.len(), 64);
        assert_eq!(hash_a, hash_a_repeat);
        assert_ne!(hash_a, raw_a);
        assert!(hash_a.bytes().all(|b| b.is_ascii_hexdigit()));
    }
}
