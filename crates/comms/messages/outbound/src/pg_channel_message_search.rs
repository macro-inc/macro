//! Postgres reads of channel messages for the search index.

use std::collections::HashMap;

use channel_types::ChannelType;
use chrono::{DateTime, Utc};
use messages_core::channel_message_search::{
    ChannelMessageBackfillPage, ChannelMessageBackfillRow, ChannelMessageForSearch,
    ChannelMessageInfo, ChannelMessageSearch,
};
use messages_core::models::SimpleMention;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Reads channel messages for the search index from MacroDB.
#[derive(Clone)]
pub struct PgChannelMessageSearch {
    pool: PgPool,
}

impl PgChannelMessageSearch {
    /// Read through `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl ChannelMessageSearch for PgChannelMessageSearch {
    type Err = sqlx::Error;

    #[tracing::instrument(skip(self))]
    async fn channel_message(
        &self,
        channel_id: Uuid,
        message_id: Uuid,
    ) -> Result<Option<ChannelMessageForSearch>, sqlx::Error> {
        let mentions: Vec<String> = sqlx::query!(
            r#"
            SELECT
                entity_type,
                entity_id
            FROM
                comms_entity_mentions
            WHERE
                source_entity_id = $1 AND source_entity_type = 'message'
            "#,
            &message_id.to_string(),
        )
        .map(|row| {
            SimpleMention {
                entity_type: row.entity_type,
                entity_id: row.entity_id,
            }
            .to_string()
        })
        .fetch_all(&self.pool)
        .await?;

        let message = sqlx::query_as!(
            ChannelMessageInfo,
            r#"
            SELECT
                c.id as "channel_id",
                c.name as "name",
                c.channel_type AS "channel_type: ChannelType",
                c.org_id as "org_id",
                m.id as "message_id",
                m.thread_id as "thread_id",
                m.sender_id as "sender_id",
                m.imported_author,
                m.content as "content",
                m.created_at as "created_at",
                m.updated_at as "updated_at",
                m.deleted_at::timestamptz as "deleted_at"
            FROM
                comms_messages m
            JOIN
                comms_channels c on m.parent_entity_type = 'channel' AND m.parent_entity_id = c.id::text
            WHERE
                m.id = $1
                AND c.id = $2
            "#,
            message_id,
            channel_id,
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(message.map(|message| ChannelMessageForSearch { message, mentions }))
    }

    #[tracing::instrument(skip(self))]
    async fn message_deletion_states(
        &self,
        message_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Option<DateTime<Utc>>>, sqlx::Error> {
        if message_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = sqlx::query!(
            r#"
            SELECT
                id,
                deleted_at::timestamptz as "deleted_at"
            FROM comms_messages
            WHERE id = ANY($1)
            "#,
            message_ids,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(|r| (r.id, r.deleted_at)).collect())
    }

    #[tracing::instrument(skip(self), err)]
    async fn channel_messages_for_backfill(
        &self,
        page: ChannelMessageBackfillPage<'_>,
    ) -> Result<Vec<ChannelMessageBackfillRow>, sqlx::Error> {
        let (created_at, message_id) = page.after.unzip();
        let channel_ids = page
            .channel_ids
            .map(|ids| ids.iter().map(Uuid::to_string).collect::<Vec<_>>());
        sqlx::query_as!(
            ChannelMessageBackfillRow,
            r#"
            SELECT parent_entity_id::uuid AS "channel_id!", id AS message_id, created_at
            FROM comms_messages
            WHERE parent_entity_type = 'channel'
              AND ($2::timestamptz IS NULL OR (created_at, id) > ($2, $3::uuid))
              AND ($4::text[] IS NULL OR parent_entity_id = ANY($4))
              AND (
                  $5::bool IS NULL
                  OR ($5 AND deleted_at IS NOT NULL)
                  OR (NOT $5 AND deleted_at IS NULL)
              )
            ORDER BY created_at ASC, id ASC
            LIMIT $1
            "#,
            page.limit,
            created_at,
            message_id,
            channel_ids.as_deref(),
            page.only_deleted,
        )
        .fetch_all(&self.pool)
        .await
    }
}
