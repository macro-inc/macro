#[cfg(test)]
mod test;

use email_types::email::service::thread::ThreadProviderMap;
use email_types::parse::db_to_service;
use email_types::{db, service};
use sqlx::PgPool;
use sqlx::types::Uuid;
use std::collections::HashSet;

/// gets a list of thread ids with the macro user id for the user
#[tracing::instrument(skip(pool), err)]
pub async fn get_paginated_thread_ids_with_macro_user_id(
    pool: &PgPool,
    thread_limit: i64,
    thread_offset: i64,
) -> anyhow::Result<Vec<(Uuid, String)>> {
    let result = sqlx::query!(
        r#"
        SELECT t.id, l.macro_id
        FROM email_threads t
        JOIN email_links l ON t.link_id = l.id
        ORDER BY t.latest_inbound_message_ts DESC NULLS LAST
        LIMIT $1 OFFSET $2
        "#,
        thread_limit,
        thread_offset
    )
    .map(|row| (row.id, row.macro_id))
    .fetch_all(pool)
    .await?;

    Ok(result)
}

/// gets a list of thread ids with the macro user id, filtered to threads updated since a given timestamp.
#[tracing::instrument(skip(pool), err)]
pub async fn get_paginated_thread_ids_with_macro_user_id_since(
    pool: &PgPool,
    thread_limit: i64,
    thread_offset: i64,
    since: chrono::DateTime<chrono::Utc>,
) -> anyhow::Result<Vec<(Uuid, String)>> {
    let result = sqlx::query!(
        r#"
        SELECT t.id, l.macro_id
        FROM email_threads t
        JOIN email_links l ON t.link_id = l.id
        WHERE t.updated_at >= $3
        ORDER BY t.latest_inbound_message_ts DESC NULLS LAST
        LIMIT $1 OFFSET $2
        "#,
        thread_limit,
        thread_offset,
        since
    )
    .map(|row| (row.id, row.macro_id))
    .fetch_all(pool)
    .await?;

    Ok(result)
}

/// gets the macro user id for each of the given threads.
///
/// Unlike the paginated variants this neither sorts nor offsets: it is a
/// primary-key lookup, so it stays short enough to run on a read replica
/// without tripping a recovery conflict. Threads that do not exist are absent
/// from the result.
#[tracing::instrument(skip(pool, thread_ids), err)]
pub async fn get_thread_ids_with_macro_user_id_by_ids(
    pool: &PgPool,
    thread_ids: &[Uuid],
) -> anyhow::Result<Vec<(Uuid, String)>> {
    let result = sqlx::query!(
        r#"
        SELECT t.id, l.macro_id
        FROM email_threads t
        JOIN email_links l ON t.link_id = l.id
        WHERE t.id = ANY($1)
        "#,
        thread_ids
    )
    .map(|row| (row.id, row.macro_id))
    .fetch_all(pool)
    .await?;

    Ok(result)
}

/// The ids of `link_id`'s threads with these provider ids, keyed by provider id.
#[tracing::instrument(skip(pool), err)]
pub async fn get_threads_by_link_id_and_provider_ids(
    pool: &PgPool,
    link_id: Uuid,
    provider_ids: &HashSet<String>,
) -> anyhow::Result<ThreadProviderMap> {
    if provider_ids.is_empty() {
        return Ok(ThreadProviderMap::new());
    }

    let provider_ids_vec: Vec<String> = provider_ids.iter().cloned().collect();

    // Execute the query with query! macro for compile-time SQL verification
    let rows = sqlx::query!(
        r#"
        SELECT id, provider_id as "provider_id!"
        FROM email_threads
        WHERE link_id = $1
        AND provider_id = ANY($2)
        "#,
        link_id,
        &provider_ids_vec
    )
    .fetch_all(pool)
    .await?;

    // Build the result map
    let thread_map = rows
        .into_iter()
        .map(|row| (row.provider_id, row.id))
        .collect();

    Ok(thread_map)
}

/// The Macro user id of the inbox that owns `thread_id`, if the thread exists.
#[tracing::instrument(skip(pool), err)]
pub async fn get_macro_id_from_thread_id(
    pool: &PgPool,
    thread_id: Uuid,
) -> anyhow::Result<Option<String>> {
    let macro_id = sqlx::query_scalar!(
        r#"
        SELECT l.macro_id
        FROM email_threads t
        JOIN email_links l ON t.link_id = l.id
        WHERE t.id = $1
        "#,
        thread_id
    )
    .fetch_optional(pool)
    .await?;

    Ok(macro_id)
}

/// Gets a single thread by ID and link_ID
#[tracing::instrument(skip(pool), err)]
pub async fn get_thread_by_id_and_link_id(
    pool: &PgPool,
    thread_id: Uuid,
    link_id: Uuid,
) -> anyhow::Result<Option<service::thread::Thread>> {
    // Fetch the thread record
    let db_thread = sqlx::query_as!(
        db::thread::Thread,
        r#"
        SELECT t.id, t.provider_id, t.link_id, t.inbox_visible, t.is_read,
               t.latest_inbound_message_ts, t.latest_outbound_message_ts,
               t.latest_non_spam_message_ts, t.created_at, t.updated_at
        FROM email_threads t
        WHERE t.id = $1 AND t.link_id = $2
        "#,
        thread_id,
        link_id,
    )
    .fetch_optional(pool)
    .await?;

    // If no thread found, return None
    if let Some(db_thread) = db_thread {
        // Convert DB thread to service thread without messages
        let thread = db_to_service::map_db_thread_to_service(db_thread, vec![]);
        Ok(Some(thread))
    } else {
        Ok(None)
    }
}

/// Returns distinct thread IDs where any of the given contact IDs appear as a sender or recipient.
#[tracing::instrument(skip(pool), err)]
pub async fn get_thread_ids_by_contact_ids(
    pool: &PgPool,
    contact_ids: &[Uuid],
) -> anyhow::Result<Vec<Uuid>> {
    if contact_ids.is_empty() {
        return Ok(Vec::new());
    }

    let thread_ids = sqlx::query_scalar!(
        r#"
        SELECT DISTINCT m.thread_id as "thread_id!"
        FROM email_messages m
        WHERE m.from_contact_id = ANY($1)
        UNION
        SELECT DISTINCT m.thread_id as "thread_id!"
        FROM email_messages m
        JOIN email_message_recipients mr ON m.id = mr.message_id
        WHERE mr.contact_id = ANY($1)
        "#,
        contact_ids
    )
    .fetch_all(pool)
    .await?;

    Ok(thread_ids)
}
