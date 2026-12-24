use app::auth::{NewRefreshToken, RefreshTokenRepo, UserRepo};
use chrono::{Duration, Utc};
use domain::auth::{Role, UserId};
use infra::repos::{PgRefreshTokenRepo, PgUserRepo};
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrations = "../../migrations")]
async fn users_email_unique_case_insensitive(pool: PgPool) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO users (id, email, name, password_hash) VALUES ('00000000-0000-0000-0000-000000000001', $1, $2, $3)")
        .bind("Admin@Atrivona.Local")
        .bind("Admin")
        .bind("hash")
        .execute(&pool)
        .await?;

    let duplicate = sqlx::query(
        "INSERT INTO users (id, email, name, password_hash) VALUES ('00000000-0000-0000-0000-000000000002', $1, $2, $3)",
    )
    .bind("admin@atrivona.local")
    .bind("Admin Duplicate")
    .bind("hash")
    .execute(&pool)
    .await;

    assert!(duplicate.is_err());
    Ok(())
}

async fn seed_user(pool: &PgPool, email: &str) -> UserId {
    let user_repo = PgUserRepo::new(pool.clone());
    let inserted = user_repo
        .insert_if_absent(email, "Test Admin", "hash", Role::Admin)
        .await
        .expect("insert_if_absent should succeed");
    assert!(inserted);
    user_repo
        .find_by_email(&email.to_ascii_lowercase())
        .await
        .expect("find_by_email should succeed")
        .expect("user should exist")
        .id
}

fn new_token(user_id: UserId, family_id: Uuid, hash_seed: char) -> NewRefreshToken {
    NewRefreshToken {
        id: Uuid::new_v4(),
        user_id,
        family_id,
        token_hash: std::iter::repeat_n(hash_seed, 64).collect(),
        expires_at: Utc::now() + Duration::days(7),
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_refresh_token_rotate_atomically_revokes_old_and_inserts_new(pool: PgPool) {
    let user_id = seed_user(&pool, "rotate@atrivona.local").await;
    let repo = PgRefreshTokenRepo::new(pool);
    let family_id = Uuid::new_v4();
    let old = new_token(user_id, family_id, 'a');
    let next = new_token(user_id, family_id, 'b');
    let replay = new_token(user_id, family_id, 'c');

    repo.insert(old.clone()).await.expect("insert old");
    let rotated = repo
        .rotate(old.id, next.clone())
        .await
        .expect("rotate should succeed");
    assert!(rotated);

    let old_after = repo
        .find_by_hash(&old.token_hash)
        .await
        .unwrap()
        .expect("old should exist");
    let next_after = repo
        .find_by_hash(&next.token_hash)
        .await
        .unwrap()
        .expect("next should exist");
    assert!(old_after.revoked_at.is_some());
    assert_eq!(old_after.replaced_by_id, Some(next.id));
    assert_eq!(next_after.family_id, family_id);
    assert!(next_after.revoked_at.is_none());

    let rotated_again = repo
        .rotate(old.id, replay.clone())
        .await
        .expect("replay rotate should return Ok(false)");
    assert!(!rotated_again);
    assert!(
        repo.find_by_hash(&replay.token_hash)
            .await
            .unwrap()
            .is_none(),
        "failed rotate must roll back replacement insert"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_refresh_token_revoke_family_marks_all_tokens_in_family_revoked(pool: PgPool) {
    let user_id = seed_user(&pool, "family@atrivona.local").await;
    let repo = PgRefreshTokenRepo::new(pool);
    let family_one = Uuid::new_v4();
    let family_two = Uuid::new_v4();
    let f1_a = new_token(user_id, family_one, '1');
    let f1_b = new_token(user_id, family_one, '2');
    let f2_a = new_token(user_id, family_two, '3');

    repo.insert(f1_a.clone()).await.unwrap();
    repo.insert(f1_b.clone()).await.unwrap();
    repo.insert(f2_a.clone()).await.unwrap();

    repo.revoke_family(family_one).await.unwrap();

    assert!(repo
        .find_by_hash(&f1_a.token_hash)
        .await
        .unwrap()
        .unwrap()
        .revoked_at
        .is_some());
    assert!(repo
        .find_by_hash(&f1_b.token_hash)
        .await
        .unwrap()
        .unwrap()
        .revoked_at
        .is_some());
    assert!(repo
        .find_by_hash(&f2_a.token_hash)
        .await
        .unwrap()
        .unwrap()
        .revoked_at
        .is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_refresh_token_revoke_all_for_user_revokes_every_family(pool: PgPool) {
    let user_one = seed_user(&pool, "user1@atrivona.local").await;
    let user_two = seed_user(&pool, "user2@atrivona.local").await;
    let repo = PgRefreshTokenRepo::new(pool);
    let u1_f1 = new_token(user_one, Uuid::new_v4(), '4');
    let u1_f2 = new_token(user_one, Uuid::new_v4(), '5');
    let u2_f1 = new_token(user_two, Uuid::new_v4(), '6');

    repo.insert(u1_f1.clone()).await.unwrap();
    repo.insert(u1_f2.clone()).await.unwrap();
    repo.insert(u2_f1.clone()).await.unwrap();

    repo.revoke_all_for_user(user_one).await.unwrap();

    assert!(repo
        .find_by_hash(&u1_f1.token_hash)
        .await
        .unwrap()
        .unwrap()
        .revoked_at
        .is_some());
    assert!(repo
        .find_by_hash(&u1_f2.token_hash)
        .await
        .unwrap()
        .unwrap()
        .revoked_at
        .is_some());
    assert!(repo
        .find_by_hash(&u2_f1.token_hash)
        .await
        .unwrap()
        .unwrap()
        .revoked_at
        .is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn pg_user_repo_insert_if_absent_is_idempotent_case_insensitively(pool: PgPool) {
    let repo = PgUserRepo::new(pool);

    let first = repo
        .insert_if_absent("Boss@Atrivona.Local", "Boss", "hash1", Role::Admin)
        .await
        .expect("first insert should succeed");
    let second = repo
        .insert_if_absent("boss@atrivona.local", "Boss Two", "hash2", Role::Admin)
        .await
        .expect("duplicate insert should be idempotent");

    assert!(first);
    assert!(!second);

    let user = repo
        .find_by_email("boss@atrivona.local")
        .await
        .unwrap()
        .expect("user should exist");
    assert_eq!(user.name, "Boss");
    assert_eq!(user.password_hash, "hash1");
    assert_eq!(user.role, Role::Admin);
}
