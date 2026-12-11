//! Raw channel message writers for seed data and tests. They skip the message
//! service's policy and side effects; product code posts through
//! `messages_core::service`.

use chrono::{DateTime, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use messages_core::models::SimpleMention;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// A channel message to write.
#[derive(Debug)]
pub struct SeedMessageOptions {
    /// The message id; `None` generates one.
    pub message_id: Option<Uuid>,
    /// The channel to post the message to.
    pub channel_id: Uuid,
    /// The user ID of the message sender.
    pub sender_id: String,
    /// The message content.
    pub content: String,
    /// Optional thread ID if this is a reply.
    pub thread_id: Option<Uuid>,
}

/// A channel message as written.
#[derive(Debug, Clone)]
pub struct SeededMessage {
    /// Message id.
    pub id: Uuid,
    /// Owning channel.
    pub channel_id: Uuid,
    /// Thread root, when the message is a reply.
    pub thread_id: Option<Uuid>,
    /// Sender user id.
    pub sender_id: MacroUserIdStr<'static>,
    /// Message content.
    pub content: String,
    /// When the message was created.
    pub created_at: DateTime<Utc>,
    /// When the message was last updated.
    pub updated_at: DateTime<Utc>,
    /// When the message was last edited.
    pub edited_at: Option<DateTime<Utc>>,
    /// When the message was deleted.
    pub deleted_at: Option<DateTime<Utc>>,
}

/// Write a channel message.
#[tracing::instrument(skip_all, fields(channel_id = %options.channel_id))]
pub async fn seed_message<'e, E>(
    executor: E,
    options: SeedMessageOptions,
) -> Result<SeededMessage, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    let message_id = options
        .message_id
        .unwrap_or_else(macro_uuid::generate_uuid_v7);
    sqlx::query!(
        r#"
        INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, sender_id, content, thread_id)
        VALUES ($1, 'channel', $2::uuid::text, $3, $4, $5)
        RETURNING
            id,
            parent_entity_id::uuid AS "channel_id!",
            sender_id,
            content,
            created_at,
            updated_at,
            thread_id,
            edited_at as "edited_at: chrono::DateTime<chrono::Utc>",
            deleted_at as "deleted_at: chrono::DateTime<chrono::Utc>"
        "#,
        message_id,
        options.channel_id,
        options.sender_id,
        options.content,
        options.thread_id
    )
    .try_map(|row| {
        Ok(SeededMessage {
            id: row.id,
            channel_id: row.channel_id,
            thread_id: row.thread_id,
            sender_id: MacroUserIdStr::parse_from_str(&row.sender_id)
                .map_err(|e| sqlx::Error::Decode(Box::new(e)))?
                .into_owned(),
            content: row.content,
            created_at: row.created_at,
            updated_at: row.updated_at,
            edited_at: row.edited_at,
            deleted_at: row.deleted_at,
        })
    })
    .fetch_one(executor)
    .await
}

/// Record `mentions` against a channel message, skipping ones it already
/// records. Returns the mentioned users who are active participants of the
/// message's channel.
#[tracing::instrument(skip_all, fields(%message_id, mentions = mentions.len()))]
pub async fn seed_message_mentions<'e, E>(
    executor: E,
    message_id: Uuid,
    mentions: &[SimpleMention],
) -> Result<Vec<String>, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    if mentions.is_empty() {
        return Ok(vec![]);
    }

    let entity_types: Vec<String> = mentions.iter().map(|m| m.entity_type.clone()).collect();
    let entity_ids: Vec<String> = mentions.iter().map(|m| m.entity_id.clone()).collect();

    sqlx::query_scalar!(
        r#"
        WITH message_channel AS (
            SELECT parent_entity_id::uuid AS channel_id
            FROM comms_messages
            WHERE parent_entity_type = 'channel' AND id = $1
        ),
        mentions_to_insert AS (
            SELECT t.entity_type, t.entity_id
            FROM UNNEST($2::text[], $3::text[]) AS t(entity_type, entity_id)
        ),
        inserted_mentions AS (
            INSERT INTO comms_entity_mentions (id, source_entity_type, source_entity_id, entity_type, entity_id, user_id)
            SELECT gen_random_uuid(), 'message', $1::text, m.entity_type, m.entity_id, NULL
            FROM mentions_to_insert m
            WHERE NOT EXISTS (
                SELECT 1 FROM comms_entity_mentions em
                WHERE em.source_entity_type = 'message'
                  AND em.source_entity_id = $1::text
                  AND em.entity_type = m.entity_type
                  AND em.entity_id = m.entity_id
            )
        )
        SELECT DISTINCT cp.user_id
        FROM mentions_to_insert m
        CROSS JOIN message_channel mc
        JOIN comms_channel_participants cp ON m.entity_id = cp.user_id
        WHERE m.entity_type = 'user'
        AND cp.channel_id = mc.channel_id
        AND cp.left_at IS NULL
        "#,
        message_id,
        &entity_types as &[String],
        &entity_ids as &[String],
    )
    .fetch_all(executor)
    .await
}
