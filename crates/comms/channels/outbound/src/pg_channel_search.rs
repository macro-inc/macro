//! Postgres channel reads for search and the search indexer.

use std::collections::HashMap;

use cached::proc_macro::cached;
use channel_types::ChannelType;
use channels_core::channel_search::ChannelSearchReads;
use channels_core::models::ChannelHistoryInfo;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Postgres channel reads for search and the search indexer.
#[derive(Clone, Debug)]
pub struct PgChannelSearch {
    pool: PgPool,
}

impl PgChannelSearch {
    /// Read through `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl ChannelSearchReads for PgChannelSearch {
    type Err = sqlx::Error;

    #[tracing::instrument(skip(self), err)]
    async fn channel_exists(&self, channel_id: Uuid) -> Result<bool, Self::Err> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM comms_channels WHERE id = $1) AS "exists!""#,
            channel_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn user_channel_ids(&self, user_id: &str) -> Result<Vec<Uuid>, Self::Err> {
        user_channel_ids(&self.pool, user_id).await
    }

    #[tracing::instrument(skip(self, user_id), fields(channels = channel_ids.len()))]
    async fn channel_history_info(
        &self,
        user_id: &str,
        channel_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ChannelHistoryInfo>, Self::Err> {
        if channel_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = sqlx::query!(
            r#"
            SELECT
                c."id" as "item_id!",
                c.created_at as "created_at!",
                c.updated_at as "updated_at!",
                uh.viewed_at as "viewed_at?",
                uh.interacted_at as "interacted_at?",
                c.owner_id as "user_id",
                c.channel_type AS "channel_type: ChannelType"
            FROM
                comms_channels c
            LEFT JOIN
                comms_activity uh ON uh.channel_id = c.id
                    AND uh.user_id = $1
            WHERE
                c.id = ANY($2)
            ORDER BY
                c.updated_at DESC
            "#,
            user_id,
            channel_ids,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| {
                let info = ChannelHistoryInfo {
                    item_id: row.item_id,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                    viewed_at: row.viewed_at.map(|dt| dt.and_utc()),
                    interacted_at: row.interacted_at.map(|dt| dt.and_utc()),
                    user_id: row.user_id,
                    channel_type: row.channel_type.to_string(),
                };
                (row.item_id, info)
            })
            .collect())
    }
}

/// Cached for five seconds per user: a search session issues several searches
/// in quick succession.
#[tracing::instrument(skip(pool, user_id))]
#[cached(
    time = 5,
    result = true,
    key = "String",
    convert = r#"{ user_id.to_string() }"#
)]
async fn user_channel_ids(pool: &PgPool, user_id: &str) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        WITH user_channels AS (
            SELECT DISTINCT c.id, c.created_at
            FROM comms_channels c
            INNER JOIN comms_channel_participants cp ON cp.channel_id = c.id
            WHERE cp.user_id = $1 AND cp.left_at IS NULL
        )
        SELECT
            id as "id!"
        FROM user_channels
        ORDER BY created_at DESC
        "#,
        user_id,
    )
    .fetch_all(pool)
    .await
}
