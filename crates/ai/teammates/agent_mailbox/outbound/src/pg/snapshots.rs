//! Snapshots of agent mail in MacroDB, and the channel participation they
//! are checked against.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use super::PgAgentMailboxError;
use agent_mailbox_core::models::ProviderMessageId;
use agent_mailbox_core::ports::{ChannelParticipants, MailSnapshotRepository};
use agent_mailbox_core::snapshots::{MailSnapshot, MailSnapshotId, StoredSnapshot};

/// Agent mail snapshots, and channel participants, in MacroDB.
#[derive(Clone)]
pub struct PgMailSnapshots {
    pool: PgPool,
}

impl PgMailSnapshots {
    /// Use this pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct SnapshotRow {
    id: Uuid,
    user_id: String,
    channel_id: Uuid,
    message_id: String,
    subject: String,
    from_address: String,
    to_addresses: Vec<String>,
    sent_at: Option<DateTime<Utc>>,
    excerpt: String,
    attachment_count: i32,
    created_at: DateTime<Utc>,
}

impl TryFrom<SnapshotRow> for MailSnapshot {
    type Error = PgAgentMailboxError;

    fn try_from(row: SnapshotRow) -> Result<Self, Self::Error> {
        let agent_user_id = MacroUserIdStr::parse_from_str(&row.user_id)
            .map_err(|_| PgAgentMailboxError::CorruptUserId)?
            .into_owned();
        let attachment_count = u16::try_from(row.attachment_count)
            .map_err(|_| PgAgentMailboxError::Corrupt("attachment count"))?;
        Ok(Self {
            snapshot_id: MailSnapshotId(row.id),
            agent_user_id,
            channel_id: row.channel_id,
            message_id: ProviderMessageId(row.message_id),
            subject: row.subject,
            from: row.from_address,
            to: row.to_addresses,
            date: row.sent_at,
            excerpt: row.excerpt,
            attachment_count,
            created_at: row.created_at,
        })
    }
}

impl MailSnapshotRepository for PgMailSnapshots {
    type Err = PgAgentMailboxError;

    #[tracing::instrument(name = "agent_mailbox.pg.store_snapshot", skip_all, err)]
    async fn store(&self, snapshot: &MailSnapshot) -> Result<StoredSnapshot, Self::Err> {
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO agent_mail_snapshots (
                id, user_id, channel_id, message_id, subject, from_address,
                to_addresses, sent_at, excerpt, attachment_count, created_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            ON CONFLICT (user_id, message_id, channel_id) DO NOTHING
            RETURNING id
            "#,
            snapshot.snapshot_id.0,
            snapshot.agent_user_id.as_ref(),
            snapshot.channel_id,
            snapshot.message_id.0,
            snapshot.subject,
            snapshot.from,
            &snapshot.to,
            snapshot.date,
            snapshot.excerpt,
            i32::from(snapshot.attachment_count),
            snapshot.created_at,
        )
        .fetch_optional(&self.pool)
        .await?;
        if let Some(id) = inserted {
            return Ok(StoredSnapshot::Created(MailSnapshotId(id)));
        }

        // Taken before, perhaps by a request racing this one: a new
        // statement sees the row the conflict waited on.
        let existing = sqlx::query_scalar!(
            r#"
            SELECT id FROM agent_mail_snapshots
            WHERE user_id = $1 AND message_id = $2 AND channel_id = $3
            "#,
            snapshot.agent_user_id.as_ref(),
            snapshot.message_id.0,
            snapshot.channel_id,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(StoredSnapshot::Existing(MailSnapshotId(existing)))
    }

    #[tracing::instrument(name = "agent_mailbox.pg.snapshot", skip_all, err)]
    async fn snapshot(&self, id: MailSnapshotId) -> Result<Option<MailSnapshot>, Self::Err> {
        let row = sqlx::query_as!(
            SnapshotRow,
            r#"
            SELECT id, user_id, channel_id, message_id, subject, from_address,
                   to_addresses, sent_at, excerpt, attachment_count, created_at
            FROM agent_mail_snapshots
            WHERE id = $1
            "#,
            id.0,
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(MailSnapshot::try_from).transpose()
    }
}

impl ChannelParticipants for PgMailSnapshots {
    type Err = PgAgentMailboxError;

    #[tracing::instrument(name = "agent_mailbox.pg.is_participant", skip_all, err)]
    async fn is_participant(
        &self,
        channel: Uuid,
        user: &MacroUserIdStr<'_>,
    ) -> Result<bool, Self::Err> {
        let found = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM comms_channel_participants
                WHERE channel_id = $1 AND user_id = $2 AND left_at IS NULL
            ) AS "found!"
            "#,
            channel,
            user.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(found)
    }
}
