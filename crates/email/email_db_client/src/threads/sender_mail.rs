//! Reads behind a search of one sender's mail: the newest messages an address
//! sent to some inboxes, and the threads where those inboxes sent mail as it.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use sqlx::types::Uuid;

#[cfg(test)]
mod test;

/// The index [`received_from`] walks, which a deploy can run ahead of.
pub const RECEIVED_FROM_INDEX: &str = "idx_email_messages_from_contact_received_occurred";

/// Whether [`RECEIVED_FROM_INDEX`] exists and is valid. Without it
/// [`received_from`] reads every message a busy sender ever sent.
#[tracing::instrument(skip(pool), err)]
pub async fn received_from_index_ready(pool: &PgPool) -> anyhow::Result<bool> {
    let ready = sqlx::query_scalar!(
        r#"
        SELECT COALESCE(
            (SELECT i.indisvalid AND i.indisready
             FROM pg_index i
             WHERE i.indexrelid = to_regclass($1)),
            FALSE
        ) AS "ready!"
        "#,
        RECEIVED_FROM_INDEX,
    )
    .fetch_one(pool)
    .await?;
    Ok(ready)
}

/// Whether `address` (lowercased) is the address of one of `link_ids`.
#[tracing::instrument(skip_all, fields(link_count = link_ids.len()), err)]
pub async fn is_inbox_address(
    pool: &PgPool,
    link_ids: &[Uuid],
    address: &str,
) -> anyhow::Result<bool> {
    let own = sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM email_links l
            WHERE l.id = ANY($1::uuid[])
              AND lower(l.email_address) = $2
        ) AS "own!"
        "#,
        link_ids,
        address,
    )
    .fetch_one(pool)
    .await?;
    Ok(own)
}

/// One message received from a sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivedMessage {
    pub thread_id: Uuid,
    /// When it was received, or stored when it carries no date.
    pub received_at: DateTime<Utc>,
}

/// The newest `limit` messages `address` (lowercased) sent to the `link_ids`
/// inboxes, received before `before`, newest first: mail neither sent from
/// those inboxes nor a draft. Each of the address's contacts in those
/// inboxes is read newest first through [`RECEIVED_FROM_INDEX`] and stops at
/// `limit`, so a busy sender costs no more than a quiet one.
#[tracing::instrument(skip_all, fields(link_count = link_ids.len(), limit), err)]
pub async fn received_from(
    pool: &PgPool,
    link_ids: &[Uuid],
    address: &str,
    before: Option<DateTime<Utc>>,
    limit: i64,
) -> anyhow::Result<Vec<ReceivedMessage>> {
    if link_ids.is_empty() || limit <= 0 {
        return Ok(Vec::new());
    }
    let mut tx = Box::pin(pool.begin()).await?;
    sqlx::query!("SET LOCAL statement_timeout = '2s'")
        .execute(&mut *tx)
        .await?;
    // The planner expects a contact to have sent a few dozen messages, and at
    // higher page costs gathers a busy sender's every message in a bitmap to
    // sort them. Walking the index newest first reads only the window.
    sqlx::query!("SET LOCAL enable_bitmapscan = off")
        .execute(&mut *tx)
        .await?;
    let messages = sqlx::query_as!(
        ReceivedMessage,
        r#"
        SELECT w.thread_id AS "thread_id!", w.received_at AS "received_at!"
        FROM email_contacts c
        CROSS JOIN LATERAL (
            SELECT m.thread_id, COALESCE(m.internal_date_ts, m.created_at) AS received_at
            FROM email_messages m
            WHERE m.from_contact_id = c.id
              AND NOT m.is_sent
              AND NOT m.is_draft
              AND COALESCE(m.internal_date_ts, m.created_at)
                  < COALESCE($3::timestamptz, 'infinity'::timestamptz)
            ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC
            LIMIT $4
        ) w
        WHERE c.link_id = ANY($1::uuid[])
          AND lower(c.email_address) = $2
        ORDER BY w.received_at DESC
        LIMIT $4
        "#,
        link_ids,
        address,
        before,
        limit,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(messages)
}

/// The threads of the `link_ids` inboxes holding a message they sent as
/// `address` (lowercased) dated at or after `after` and before `before`, or
/// a draft from it; `None` when those inboxes hold more than `limit` such
/// sent messages and drafts in all, from any address, to look through.
///
/// Sent mail is read per inbox in date order through the partial
/// `idx_email_messages_link_id_sent_date` index and drafts through
/// `idx_email_messages_drafts_view`, each stopping one row past `limit`.
/// Mail without a date is left out: the index sorts it by when it was
/// indexed, and the search matches it whatever its thread.
#[tracing::instrument(skip_all, fields(link_count = link_ids.len(), limit), err)]
pub async fn own_mail_threads(
    pool: &PgPool,
    link_ids: &[Uuid],
    address: &str,
    after: DateTime<Utc>,
    before: Option<DateTime<Utc>>,
    limit: usize,
) -> anyhow::Result<Option<Vec<Uuid>>> {
    if link_ids.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let per_link = i64::try_from(limit).unwrap_or(i64::MAX - 1) + 1;
    let mut tx = Box::pin(pool.begin()).await?;
    sqlx::query!("SET LOCAL statement_timeout = '2s'")
        .execute(&mut *tx)
        .await?;
    // With statistics that undercount an inbox's sent mail, the planner reads
    // it through the link-only sent index and filters every message by date.
    // Ordering by date with sorting penalized keeps it on the dated index.
    sqlx::query!("SET LOCAL enable_sort = off")
        .execute(&mut *tx)
        .await?;
    let rows = sqlx::query!(
        r#"
        WITH senders AS MATERIALIZED (
            SELECT c.id
            FROM email_contacts c
            WHERE c.link_id = ANY($1::uuid[])
              AND lower(c.email_address) = $2
        )
        SELECT own.thread_id AS "thread_id!",
               EXISTS (SELECT 1 FROM senders s WHERE s.id = own.from_contact_id) AS "from_sender!"
        FROM unnest($1::uuid[]) AS links(link_id)
        CROSS JOIN LATERAL (
            (SELECT m.thread_id, m.from_contact_id
             FROM email_messages m
             WHERE m.link_id = links.link_id
               AND m.is_sent
               AND NOT m.is_draft
               AND m.internal_date_ts >= $3
               AND m.internal_date_ts < COALESCE($4::timestamptz, 'infinity'::timestamptz)
             ORDER BY m.internal_date_ts
             LIMIT $5)
            UNION ALL
            (SELECT m.thread_id, m.from_contact_id
             FROM email_messages m
             WHERE m.link_id = links.link_id
               AND m.is_draft
             LIMIT $5)
        ) own
        "#,
        link_ids,
        address,
        after,
        before,
        per_link,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    if rows.len() > limit {
        return Ok(None);
    }
    let mut seen = HashSet::new();
    Ok(Some(
        rows.into_iter()
            .filter(|row| row.from_sender)
            .map(|row| row.thread_id)
            .filter(|thread| seen.insert(*thread))
            .collect(),
    ))
}
