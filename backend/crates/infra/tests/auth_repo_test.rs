use sqlx::PgPool;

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
