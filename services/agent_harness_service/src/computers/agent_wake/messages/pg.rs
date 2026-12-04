//! [`TeammateAudience`] over Postgres: reads the comms tables (a message's
//! channel, its members, a thread's posters) and `team_agents`.

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

use super::{PostedMessage, TeammateAudience};
use crate::computers::agent_wake::WakeCause;

/// [`TeammateAudience`] over the comms and team agent tables.
#[derive(Clone)]
pub struct PgTeammateAudience {
    pool: PgPool,
}

impl PgTeammateAudience {
    /// Read from `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl TeammateAudience for PgTeammateAudience {
    #[tracing::instrument(name = "computer.wake_audience", skip_all, err)]
    async fn teammates_to_wake(
        &self,
        message: &PostedMessage,
    ) -> anyhow::Result<Vec<(MacroUserIdStr<'static>, WakeCause)>> {
        // Starts from the message's mentions and its channel's members, so
        // it reads only those rows, however many teammates there are.
        let rows = sqlx::query!(
            r#"
            SELECT
                ta.user_id AS "user_id!",
                (ta.user_id = ANY($3)) AS "mentioned!"
            FROM (
                SELECT unnest($3::text[]) AS user_id
                UNION
                SELECT cp.user_id
                FROM comms_channel_participants cp
                JOIN comms_channels c ON c.id = cp.channel_id
                WHERE cp.channel_id = $1
                  AND cp.left_at IS NULL
                  AND (
                    c.channel_type = 'direct_message'
                    OR EXISTS (
                        SELECT 1
                        FROM comms_messages m
                        WHERE (m.id = $4 OR m.thread_id = $4)
                          AND m.sender_id = cp.user_id
                          AND m.kind = 'message'
                          AND m.deleted_at IS NULL
                    )
                  )
            ) candidate
            JOIN team_agents ta ON ta.user_id = candidate.user_id
            WHERE ta.user_id <> $2
            "#,
            message.channel,
            message.sender,
            &message.mentioned,
            message.thread,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let Ok(agent) = MacroUserIdStr::try_from(row.user_id) else {
                    tracing::warn!("a team agent's user id is not a Macro user id; not woken");
                    return None;
                };
                let cause = if row.mentioned {
                    WakeCause::Mention
                } else {
                    WakeCause::ChannelMessage
                };
                Some((agent, cause))
            })
            .collect())
    }
}
