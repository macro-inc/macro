use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

async fn is_claimed(pool: &PgPool, email: &str) -> bool {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM mobile_welcome_email WHERE email = $1)",
    )
    .bind(email)
    .fetch_one(pool)
    .await
    .expect("read claim")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn claim_and_release_mobile_welcome_email(pool: PgPool) -> anyhow::Result<()> {
    let claims = PgMobileWelcomeEmailClaims::new(pool.clone());
    let email = "Test@Example.com";

    // Not claimed initially
    assert!(!is_claimed(&pool, "test@example.com").await);

    // The first claim wins, stored lowercased
    assert!(claims.claim(email).await?);
    assert!(is_claimed(&pool, "test@example.com").await);

    // A second claim, in any case, loses
    assert!(!claims.claim(email).await?);
    assert!(!claims.claim("test@example.com").await?);

    // Releasing (in any case) frees the address to be claimed again
    claims.release("TEST@example.com").await?;
    assert!(!is_claimed(&pool, "test@example.com").await);
    assert!(claims.claim(email).await?);

    // Releasing an unclaimed address is not an error
    claims.release("never@example.com").await?;

    Ok(())
}
