use email_labels_core::statements::LabelStatements;
use email_labels_outbound::PgLabelState;
use email_types::parse::db_to_service;

use chrono::{DateTime, Utc};
use email_types::db;
use email_types::service::message;
use email_types::service::message::{MessageWithBodyReplyless, ParsedSearchMessage};
use futures::future::join_all;
use sqlx::PgPool;
use sqlx::types::Uuid;
use std::collections::HashSet;

/// retreive a parsed search message by its id.
/// returns None if no message was found.
#[tracing::instrument(skip(pool), err)]
pub async fn get_parsed_search_message_by_id(
    pool: &PgPool,
    message_id: &Uuid,
) -> anyhow::Result<Option<message::ParsedSearchMessage>> {
    let mut conn = pool.acquire().await?;

    // Only fetch parsed body
    let db_message = sqlx::query_as!(
        db::message::Message,
        r#"
        SELECT
            m.id, m.provider_id, m.global_id, m.link_id, m.thread_id, m.provider_thread_id, m.provider_history_id,
            m.replying_to_id, m.internal_date_ts, m.snippet, m.size_estimate, m.subject, m.from_name,
            m.from_contact_id, m.sent_at, m.has_attachments, m.is_read, m.is_starred, m.is_sent, m.is_draft,
            m.body_text as body_text,
            m.body_html_sanitized as body_html_sanitized,
            NULL::TEXT as body_macro,
            m.headers_jsonb, m.created_at, m.updated_at
        FROM email_messages m
        JOIN email_links l ON m.link_id = l.id
        WHERE m.id = $1
        "#,
        message_id,
    )
        .fetch_optional(&mut *conn)
        .await?;

    let db_message: db::message::Message = if let Some(db_message) = db_message {
        db_message
    } else {
        return Ok(None);
    };

    let message_ids: Vec<Uuid> = vec![db_message.id];

    let senders_map =
        email_contacts_outbound::get::get_senders_contacts_map(&mut *conn, &message_ids).await?;

    let recipients_map =
        email_contacts_outbound::get::fetch_db_recipients_in_bulk(&mut *conn, &message_ids).await?;

    let labels_map = PgLabelState(&mut conn)
        .message_labels_in_bulk(&message_ids)
        .await?;
    let excluded = fetch_excluded_from_search(&mut *conn, &message_ids).await?;

    let sender = db_message
        .from_contact_id
        .and_then(|id| senders_map.get(&id).cloned());
    let recipients = recipients_map
        .get(&db_message.id)
        .cloned()
        .unwrap_or_default();
    let labels = labels_map.get(&db_message.id).cloned().unwrap_or_default();

    let service_message = db_to_service::map_attachmentless_db_message_to_service(
        db_message, sender, recipients, None, labels,
    );

    Ok(Some(with_search_exclusion(
        ParsedSearchMessage::from(MessageWithBodyReplyless::from(service_message)),
        &excluded,
    )))
}

/// Get parsed search messages for multiple threads at once.
#[tracing::instrument(skip(pool), err)]
pub async fn get_parsed_search_messages_by_thread_ids(
    pool: &PgPool,
    thread_ids: &[Uuid],
) -> anyhow::Result<Vec<message::ParsedSearchMessage>> {
    let mut conn = pool.acquire().await?;

    let db_messages: Vec<db::message::Message> = sqlx::query_as!(
        db::message::Message,
        r#"
        SELECT
            id,
            provider_id,
            global_id,
            thread_id,
            provider_thread_id,
            replying_to_id,
            link_id,
            provider_history_id,
            internal_date_ts,
            snippet,
            size_estimate,
            subject,
            from_name,
            from_contact_id,
            sent_at,
            has_attachments,
            is_read,
            is_starred,
            is_sent,
            is_draft,
            headers_jsonb,
            created_at,
            updated_at,
            body_text as body_text,
            body_html_sanitized as body_html_sanitized,
            NULL::TEXT as body_macro
        FROM email_messages
        WHERE thread_id = ANY($1)
        ORDER BY internal_date_ts DESC NULLS LAST
        "#,
        thread_ids
    )
    .fetch_all(&mut *conn)
    .await?;

    if db_messages.is_empty() {
        return Ok(Vec::new());
    }

    let message_ids: Vec<Uuid> = db_messages.iter().map(|m| m.id).collect();

    let senders_map =
        email_contacts_outbound::get::get_senders_contacts_map(&mut *conn, &message_ids).await?;
    let recipients_map =
        email_contacts_outbound::get::fetch_db_recipients_in_bulk(&mut *conn, &message_ids).await?;
    let labels_map = PgLabelState(&mut conn)
        .message_labels_in_bulk(&message_ids)
        .await?;
    let excluded = fetch_excluded_from_search(&mut *conn, &message_ids).await?;

    let tasks: Vec<_> = db_messages
        .into_iter()
        .map(|message| {
            let senders_map = &senders_map;
            let recipients_map = &recipients_map;
            let labels_map = &labels_map;
            let excluded = &excluded;

            async move {
                let sender = message
                    .from_contact_id
                    .and_then(|id| senders_map.get(&id).cloned());
                let recipients = recipients_map.get(&message.id).cloned().unwrap_or_default();
                let labels = labels_map.get(&message.id).cloned().unwrap_or_default();

                let service_message = db_to_service::map_attachmentless_db_message_to_service(
                    message, sender, recipients, None, labels,
                );

                with_search_exclusion(
                    ParsedSearchMessage::from(MessageWithBodyReplyless::from(service_message)),
                    excluded,
                )
            }
        })
        .collect();

    let result = join_all(tasks).await;

    Ok(result)
}

/// Where a newest-first read of a thread's messages stands: the sort key of
/// the last message it read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadMessageKey {
    /// The message's date, or when it was stored if it has none.
    pub date: DateTime<Utc>,
    pub id: Uuid,
}

/// One page of a thread's messages, newest first.
#[derive(Debug)]
pub struct ThreadMessagesPage {
    pub messages: Vec<message::ParsedSearchMessage>,
    /// The key of the page's last message, which the next page reads after.
    pub last: Option<ThreadMessageKey>,
}

/// Up to `limit` messages of a thread, newest first, after `after` (from the
/// newest when `None`). Pages follow each message's key, its date and then its
/// id, a total order: a message deleted, added or moved between two pages never
/// shifts another one past the page boundary, and equal dates never put a
/// message on two pages or none.
#[tracing::instrument(skip(pool), err)]
pub async fn get_parsed_search_messages_page_by_thread_id(
    pool: &PgPool,
    thread_id: Uuid,
    after: Option<ThreadMessageKey>,
    limit: i64,
) -> anyhow::Result<ThreadMessagesPage> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '30s'")
        .execute(&mut *tx)
        .await?;

    // The order is `idx_email_messages_thread_id_effective_date_desc`'s, with
    // the id breaking ties: the scan stops after the page, reading past it
    // only the messages that share the last one's date.
    let db_messages: Vec<db::message::Message> = sqlx::query_as!(
        db::message::Message,
        r#"
        SELECT
            id,
            provider_id,
            global_id,
            thread_id,
            provider_thread_id,
            replying_to_id,
            link_id,
            provider_history_id,
            internal_date_ts,
            snippet,
            size_estimate,
            subject,
            from_name,
            from_contact_id,
            sent_at,
            has_attachments,
            is_read,
            is_starred,
            is_sent,
            is_draft,
            headers_jsonb,
            created_at,
            updated_at,
            -- No body attributes
            body_text as body_text,
            body_html_sanitized as body_html_sanitized,
            NULL::TEXT as body_macro
        FROM email_messages
        WHERE thread_id = $1
          AND (COALESCE(internal_date_ts, created_at), id)
              < (COALESCE($2::timestamptz, 'infinity'),
                 COALESCE($3::uuid, 'ffffffff-ffff-ffff-ffff-ffffffffffff'))
        ORDER BY COALESCE(internal_date_ts, created_at) DESC, id DESC
        LIMIT $4
        "#,
        thread_id,
        after.map(|key| key.date),
        after.map(|key| key.id),
        limit
    )
    .fetch_all(&mut *tx)
    .await?;

    let last = db_messages.last().map(|message| ThreadMessageKey {
        date: message.internal_date_ts.unwrap_or(message.created_at),
        id: message.id,
    });
    if db_messages.is_empty() {
        tx.commit().await?;
        tracing::trace!("no messages found");
        return Ok(ThreadMessagesPage {
            messages: Vec::new(),
            last,
        });
    }

    let message_ids: Vec<Uuid> = db_messages.iter().map(|m| m.id).collect();

    let senders_map =
        email_contacts_outbound::get::get_senders_contacts_map(&mut *tx, &message_ids).await?;

    let recipients_map =
        email_contacts_outbound::get::fetch_db_recipients_in_bulk(&mut *tx, &message_ids).await?;

    let labels_map = PgLabelState(&mut tx)
        .message_labels_in_bulk(&message_ids)
        .await?;
    let excluded = fetch_excluded_from_search(&mut *tx, &message_ids).await?;
    tx.commit().await?;

    let tasks: Vec<_> = db_messages
        .into_iter()
        .map(|message| {
            let senders_map = &senders_map;
            let recipients_map = &recipients_map;
            let labels_map = &labels_map;
            let excluded = &excluded;

            async move {
                let sender = message
                    .from_contact_id
                    .and_then(|id| senders_map.get(&id).cloned());
                let recipients = recipients_map.get(&message.id).cloned().unwrap_or_default();
                let labels = labels_map.get(&message.id).cloned().unwrap_or_default();

                let service_message = db_to_service::map_attachmentless_db_message_to_service(
                    message, sender, recipients, None, labels,
                );

                with_search_exclusion(
                    ParsedSearchMessage::from(MessageWithBodyReplyless::from(service_message)),
                    excluded,
                )
            }
        })
        .collect();

    Ok(ThreadMessagesPage {
        messages: join_all(tasks).await,
        last,
    })
}

/// Message ids search leaves out, by their mailbox facts: in Trash or Junk, or
/// gone at the provider. The facts read Gmail labels, Outlook folder state and
/// pending organization commands alike, so an Outlook move made in Macro
/// counts as soon as it is accepted. Every stored message has a facts row, so
/// an id without one was deleted after the loader read it and is left out too.
pub(super) async fn fetch_excluded_from_search<'e, E>(
    executor: E,
    message_ids: &[Uuid],
) -> anyhow::Result<HashSet<Uuid>>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    if message_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let searchable: HashSet<Uuid> = sqlx::query_scalar!(
        r#"
        SELECT f.id AS "id!"
        FROM email_message_mailbox_facts f
        WHERE f.id = ANY($1) AND NOT (f.in_trash OR f.in_junk OR NOT f.is_present)
        "#,
        message_ids
    )
    .fetch_all(executor)
    .await?
    .into_iter()
    .collect();
    Ok(message_ids
        .iter()
        .copied()
        .filter(|id| !searchable.contains(id))
        .collect())
}

fn with_search_exclusion(
    mut message: ParsedSearchMessage,
    excluded: &HashSet<Uuid>,
) -> ParsedSearchMessage {
    message.excluded_from_search = excluded.contains(&message.db_id);
    message
}
