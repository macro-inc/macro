use std::time::Duration;

use sqlx::postgres::PgListener;

use super::*;

const CHANNEL: &str = "pending_email_sends_changed";

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_draft"))
)]
async fn pending_send_changes_follow_committed_ledger_and_provider_status(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let mut listener = PgListener::connect_with(&pool).await?;
    listener.listen(CHANNEL).await?;

    let repo = EmailPgRepo::new(pool.clone());
    let actor = actor();
    let attempt_id = SendAttemptId(Uuid::now_v7());
    repo.admit_send(&actor, link(), attempt_id, prepared())
        .await?;
    assert_eq!(next(&mut listener).await?, actor.as_ref());

    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE email_scheduled_messages SET processing = true WHERE message_id = $1")
        .bind(message())
        .execute(&mut *tx)
        .await?;
    tx.rollback().await?;
    sqlx::query("SELECT pg_notify($1, 'barrier')")
        .bind(CHANNEL)
        .execute(&pool)
        .await?;
    assert_eq!(next(&mut listener).await?, "barrier");

    // The schedule may be operated by someone else. Route from the attempt
    // ledger, whose actor also owns the pending-email read.
    sqlx::query(
        "UPDATE email_scheduled_messages SET processing = true, actor_id = $2 WHERE message_id = $1",
    )
    .bind(message())
    .bind("macro|delegate@example.test")
    .execute(&pool)
    .await?;
    assert_eq!(next(&mut listener).await?, actor.as_ref());

    sqlx::query(
        "INSERT INTO email_mailbox_drafts (message_id, link_id, generation, actor_id, desired_content)
         VALUES ($1, $2, 1, 'macro|delegate@example.test', '{}')",
    )
    .bind(message())
    .bind(link())
    .execute(&pool)
    .await?;
    assert_eq!(next(&mut listener).await?, actor.as_ref());

    sqlx::query(
        "UPDATE email_mailbox_drafts SET error_code = 'send_unknown' WHERE message_id = $1",
    )
    .bind(message())
    .execute(&pool)
    .await?;
    assert_eq!(next(&mut listener).await?, actor.as_ref());

    // Provider completion already flips the attempt's sent bit in Postgres.
    sqlx::query("UPDATE email_messages SET is_sent = true WHERE id = $1")
        .bind(message())
        .execute(&pool)
        .await?;
    assert_eq!(next(&mut listener).await?, actor.as_ref());
    Ok(())
}

async fn next(listener: &mut PgListener) -> anyhow::Result<String> {
    let frame = tokio::time::timeout(Duration::from_secs(2), listener.recv()).await??;
    Ok(frame.payload().to_owned())
}
