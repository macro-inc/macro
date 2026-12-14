#[cfg(test)]
mod test;

use email_types::email::service::thread;
use email_types::parse;
use sqlx::types::Uuid;
use sqlx::{PgConnection, PgPool};

/// inserts a thread object into the database using the provided transaction
///
/// On conflict the update is skipped entirely when it would be a no-op
/// (incoming `latest_inbound_message_ts` is NULL or unchanged), so redelivered
/// backfill/sync work neither rewrites the row nor wipes a populated
/// timestamp with NULL.
#[tracing::instrument(skip(conn, service_thread), err)]
pub async fn insert_thread(
    conn: &mut PgConnection,
    service_thread: &thread::Thread,
    link_id: Uuid,
) -> anyhow::Result<Uuid> {
    if let Some(provider_id) = service_thread.provider_id.as_deref() {
        crate::provider_identity::lock_provider_thread(conn, link_id, provider_id).await?;
    }
    let db_thread = parse::service_to_db::map_service_thread_to_db(service_thread, link_id);

    let result = sqlx::query_scalar!(
        r#"
        INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, is_read, latest_inbound_message_ts,
                             latest_outbound_message_ts, latest_non_spam_message_ts)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        ON CONFLICT (link_id, provider_id) WHERE provider_id IS NOT NULL DO UPDATE
        SET
            latest_inbound_message_ts = EXCLUDED.latest_inbound_message_ts,
            updated_at = NOW()
        WHERE
            EXCLUDED.latest_inbound_message_ts IS NOT NULL AND
            email_threads.latest_inbound_message_ts IS DISTINCT FROM EXCLUDED.latest_inbound_message_ts
        RETURNING id
        "#,
        db_thread.id,
        db_thread.provider_id,
        db_thread.link_id,
        db_thread.inbox_visible,
        db_thread.is_read,
        db_thread.latest_inbound_message_ts,
        db_thread.latest_outbound_message_ts,
        db_thread.latest_non_spam_message_ts,
    )
        .fetch_optional(&mut *conn)
        .await?;

    if let Some(id) = result {
        return Ok(id);
    }

    // The conflicting row already holds this data; fetch its id.
    let existing_id = sqlx::query_scalar!(
        r#"
        SELECT id FROM email_threads
        WHERE link_id = $1 AND provider_id = $2
        "#,
        db_thread.link_id,
        db_thread.provider_id,
    )
    .fetch_one(&mut *conn)
    .await?;

    Ok(existing_id)
}

/// A thread row with no metadata yet, for writers that fill it in afterwards.
pub fn blank_thread(thread_provider_id: &str, link_id: Uuid) -> thread::Thread {
    thread::Thread {
        db_id: macro_uuid::generate_uuid_v7(),
        provider_id: Some(thread_provider_id.to_string()),
        link_id,
        inbox_visible: false,
        is_read: false,
        latest_inbound_message_ts: None,
        latest_outbound_message_ts: None,
        latest_non_spam_message_ts: None,
        created_at: Default::default(),
        updated_at: Default::default(),
        messages: vec![],
    }
}

/// Inserts a thread with no metadata, returning its id, or `None` when the
/// mailbox already has the thread, including when a concurrent insert won.
#[tracing::instrument(skip(pool), err)]
pub async fn insert_blank_thread(
    pool: &PgPool,
    thread_provider_id: &str,
    link_id: Uuid,
) -> anyhow::Result<Option<Uuid>> {
    let thread = blank_thread(thread_provider_id, link_id);

    let mut tx = pool.begin().await?;
    let id = insert_thread(&mut tx, &thread, link_id).await?;
    tx.commit().await?;
    Ok((id == thread.db_id).then_some(id))
}
