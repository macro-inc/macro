//! Reads behind a search of one thread set a window at a time: the Sent or
//! Calendar view's threads by their newest message, newest first, through an
//! index in that order, so each read stops at its limit, and the set's
//! threads holding a draft without a date, which the search index times by
//! when it indexed the draft, not by any message.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use sqlx::types::Uuid;

#[cfg(test)]
mod test;

/// The index the Sent window walks, which a deploy can run ahead of.
pub const SENT_WINDOW_INDEX: &str = "idx_email_threads_sent_view_latest_ts_id";

/// The index the Calendar window walks.
pub const CALENDAR_WINDOW_INDEX: &str = "idx_email_threads_calendar_view";

/// A thread set read a window at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowSet {
    /// Threads with a sent message out of the trash, as the Sent view lists
    /// them and `latest_outbound_message_ts` records.
    Sent,
    /// Threads with an invitation, as the Calendar view lists them.
    Calendar,
}

impl WindowSet {
    /// The index this set's window walks.
    pub fn index(self) -> &'static str {
        match self {
            Self::Sent => SENT_WINDOW_INDEX,
            Self::Calendar => CALENDAR_WINDOW_INDEX,
        }
    }
}

/// One thread of a set and the time of its newest message outside Trash and
/// Junk, or of its last update when it has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowThread {
    pub id: Uuid,
    pub latest_at: DateTime<Utc>,
}

/// What one window read found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetWindowRows {
    /// More threads at or after the window's start than the read takes.
    TooManyNewer,
    Threads {
        /// The threads of the set holding a draft without a date, read
        /// beside the first window only.
        undated: Vec<Uuid>,
        /// The threads at or after the window's start.
        newer: Vec<Uuid>,
        /// The newest threads below it, newest first.
        window: Vec<WindowThread>,
    },
}

struct Row {
    id: Uuid,
    latest_at: DateTime<Utc>,
    newer: bool,
}

/// One window of `set` in the `link_ids` inboxes starting below `before`:
/// the newest `limit` threads whose newest message is before it, newest
/// first, and with `newer_limit` every thread at or after it and every
/// thread of the set holding a draft without a date, or `TooManyNewer` when
/// more than `newer_limit` of those two lie in all the inboxes together.
/// Each inbox is read in the order of [`WindowSet::index`], stopping at each
/// limit, and its undated drafts through `idx_email_messages_drafts_view`.
#[tracing::instrument(
    skip(pool, link_ids),
    fields(
        link_count = link_ids.len(),
        newer_count = tracing::field::Empty,
        undated_count = tracing::field::Empty
    ),
    err
)]
pub async fn set_window(
    pool: &PgPool,
    set: WindowSet,
    link_ids: &[Uuid],
    before: Option<DateTime<Utc>>,
    newer_limit: Option<usize>,
    limit: usize,
) -> anyhow::Result<SetWindowRows> {
    if link_ids.is_empty() {
        return Ok(SetWindowRows::Threads {
            undated: Vec::new(),
            newer: Vec::new(),
            window: Vec::new(),
        });
    }
    let mut tx = Box::pin(pool.begin()).await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *tx)
        .await?;
    let undated = match newer_limit {
        None => Vec::new(),
        Some(newer_limit) => {
            let undated = undated_threads(&mut tx, set, link_ids, rows_past(newer_limit)).await?;
            if undated.len() > newer_limit {
                return Ok(SetWindowRows::TooManyNewer);
            }
            undated
        }
    };
    let newer_limit = newer_limit.map(|newer_limit| newer_limit.saturating_sub(undated.len()));
    let newer_rows = newer_limit.map_or(0, rows_past);
    let per_link = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows = match set {
        WindowSet::Sent => {
            sqlx::query_as!(
                Row,
                r#"
                (SELECT n.id AS "id!", n.latest_at AS "latest_at!", TRUE AS "newer!"
                 FROM unnest($1::uuid[]) AS links(link_id)
                 CROSS JOIN LATERAL (
                     SELECT t.id, COALESCE(t.latest_non_spam_message_ts, t.updated_at) AS latest_at
                     FROM email_threads t
                     WHERE t.link_id = links.link_id
                       AND t.latest_outbound_message_ts IS NOT NULL
                       AND COALESCE(t.latest_non_spam_message_ts, t.updated_at)
                           >= COALESCE($2::timestamptz, 'infinity'::timestamptz)
                     ORDER BY COALESCE(t.latest_non_spam_message_ts, t.updated_at) DESC, t.id DESC
                     LIMIT $3
                 ) n
                 LIMIT $3)
                UNION ALL
                (SELECT w.id, w.latest_at, FALSE
                 FROM unnest($1::uuid[]) AS links(link_id)
                 CROSS JOIN LATERAL (
                     SELECT t.id, COALESCE(t.latest_non_spam_message_ts, t.updated_at) AS latest_at
                     FROM email_threads t
                     WHERE t.link_id = links.link_id
                       AND t.latest_outbound_message_ts IS NOT NULL
                       AND COALESCE(t.latest_non_spam_message_ts, t.updated_at)
                           < COALESCE($2::timestamptz, 'infinity'::timestamptz)
                     ORDER BY COALESCE(t.latest_non_spam_message_ts, t.updated_at) DESC, t.id DESC
                     LIMIT $4
                 ) w)
                "#,
                link_ids,
                before,
                newer_rows,
                per_link,
            )
            .fetch_all(&mut *tx)
            .await?
        }
        WindowSet::Calendar => {
            sqlx::query_as!(
                Row,
                r#"
                (SELECT n.id AS "id!", n.latest_at AS "latest_at!", TRUE AS "newer!"
                 FROM unnest($1::uuid[]) AS links(link_id)
                 CROSS JOIN LATERAL (
                     SELECT t.id, COALESCE(t.latest_non_spam_message_ts, t.updated_at) AS latest_at
                     FROM email_threads t
                     WHERE t.link_id = links.link_id
                       AND t.has_calendar_attachment
                       AND COALESCE(t.latest_non_spam_message_ts, t.updated_at)
                           >= COALESCE($2::timestamptz, 'infinity'::timestamptz)
                     ORDER BY COALESCE(t.latest_non_spam_message_ts, t.updated_at) DESC, t.id DESC
                     LIMIT $3
                 ) n
                 LIMIT $3)
                UNION ALL
                (SELECT w.id, w.latest_at, FALSE
                 FROM unnest($1::uuid[]) AS links(link_id)
                 CROSS JOIN LATERAL (
                     SELECT t.id, COALESCE(t.latest_non_spam_message_ts, t.updated_at) AS latest_at
                     FROM email_threads t
                     WHERE t.link_id = links.link_id
                       AND t.has_calendar_attachment
                       AND COALESCE(t.latest_non_spam_message_ts, t.updated_at)
                           < COALESCE($2::timestamptz, 'infinity'::timestamptz)
                     ORDER BY COALESCE(t.latest_non_spam_message_ts, t.updated_at) DESC, t.id DESC
                     LIMIT $4
                 ) w)
                "#,
                link_ids,
                before,
                newer_rows,
                per_link,
            )
            .fetch_all(&mut *tx)
            .await?
        }
    };
    tx.commit().await?;

    let mut newer = Vec::new();
    let mut window = Vec::new();
    for row in rows {
        if row.newer {
            newer.push(row.id);
        } else {
            window.push(WindowThread {
                id: row.id,
                latest_at: row.latest_at,
            });
        }
    }
    let span = tracing::Span::current();
    span.record("newer_count", newer.len());
    span.record("undated_count", undated.len());
    if newer_limit.is_some_and(|newer_limit| newer.len() > newer_limit) {
        return Ok(SetWindowRows::TooManyNewer);
    }
    window.sort_by(|a, b| b.latest_at.cmp(&a.latest_at).then(b.id.cmp(&a.id)));
    window.truncate(limit);
    Ok(SetWindowRows::Threads {
        undated,
        newer,
        window,
    })
}

/// One row past `limit`, as a query's `LIMIT`, so a read shows when more lie
/// there.
fn rows_past(limit: usize) -> i64 {
    i64::try_from(limit)
        .unwrap_or(i64::MAX - 1)
        .saturating_add(1)
}

/// The threads of `set` in the `link_ids` inboxes holding a draft without a
/// date, at most `limit` in all.
async fn undated_threads(
    tx: &mut sqlx::PgConnection,
    set: WindowSet,
    link_ids: &[Uuid],
    limit: i64,
) -> anyhow::Result<Vec<Uuid>> {
    let threads = match set {
        WindowSet::Sent => {
            sqlx::query_scalar!(
                r#"
                SELECT u.thread_id AS "thread_id!"
                FROM unnest($1::uuid[]) AS links(link_id)
                CROSS JOIN LATERAL (
                    SELECT DISTINCT m.thread_id
                    FROM email_messages m
                    JOIN email_threads t ON t.id = m.thread_id
                    WHERE m.link_id = links.link_id
                      AND m.is_draft
                      AND m.internal_date_ts IS NULL
                      AND t.latest_outbound_message_ts IS NOT NULL
                    LIMIT $2
                ) u
                LIMIT $2
                "#,
                link_ids,
                limit,
            )
            .fetch_all(&mut *tx)
            .await?
        }
        WindowSet::Calendar => {
            sqlx::query_scalar!(
                r#"
                SELECT u.thread_id AS "thread_id!"
                FROM unnest($1::uuid[]) AS links(link_id)
                CROSS JOIN LATERAL (
                    SELECT DISTINCT m.thread_id
                    FROM email_messages m
                    JOIN email_threads t ON t.id = m.thread_id
                    WHERE m.link_id = links.link_id
                      AND m.is_draft
                      AND m.internal_date_ts IS NULL
                      AND t.has_calendar_attachment
                    LIMIT $2
                ) u
                LIMIT $2
                "#,
                link_ids,
                limit,
            )
            .fetch_all(&mut *tx)
            .await?
        }
    };
    Ok(threads)
}
