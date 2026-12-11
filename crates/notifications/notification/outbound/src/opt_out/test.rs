use super::*;
use crate::repository::NotificationDbOps;
use cowlike::CowLike;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{email}"))
        .unwrap()
        .into_owned()
}

fn email(address: &str) -> Email<Lowercase<'_>> {
    Email::parse_from_str(address).unwrap().lowercase()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mute_all_is_idempotent_and_read_by_delivery(pool: PgPool) -> Result<(), Report> {
    let repo = PgOptOutRepository(pool.clone());
    repo.mute_all(user("a@example.com")).await?;
    repo.mute_all(user("a@example.com")).await?;

    let rows = sqlx::query_scalar!(
        "SELECT count(*) FROM user_mute_notification WHERE user_id = 'macro|a@example.com'"
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(rows, Some(1));

    let muted = pool
        .get_muted_users(&[user("a@example.com"), user("b@example.com")])
        .await?;
    assert_eq!(
        muted.into_iter().collect::<Vec<_>>(),
        vec![user("a@example.com")]
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unmute_all_removes_only_that_user(pool: PgPool) -> Result<(), Report> {
    let repo = PgOptOutRepository(pool.clone());
    repo.mute_all(user("a@example.com")).await?;
    repo.mute_all(user("b@example.com")).await?;

    repo.unmute_all(user("a@example.com")).await?;
    // Unmuting a user who isn't muted is not an error.
    repo.unmute_all(user("c@example.com")).await?;

    let muted = pool
        .get_muted_users(&[user("a@example.com"), user("b@example.com")])
        .await?;
    assert_eq!(
        muted.into_iter().collect::<Vec<_>>(),
        vec![user("b@example.com")]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("email_unsubscribe_list"))
)]
async fn unsubscribe_email_stores_the_lowercase_address_once(pool: PgPool) -> Result<(), Report> {
    let repo = PgOptOutRepository(pool.clone());
    repo.unsubscribe_email(email("A@example.com")).await?;
    repo.unsubscribe_email(email("NeW@example.com")).await?;

    let emails =
        sqlx::query_scalar!("SELECT email FROM notification_email_unsubscribe ORDER BY email")
            .fetch_all(&pool)
            .await?;
    assert_eq!(
        emails,
        vec![
            "a@example.com",
            "b@example.com",
            "c@example.com",
            "new@example.com"
        ]
    );

    Ok(())
}
