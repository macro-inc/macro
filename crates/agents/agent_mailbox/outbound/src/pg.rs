//! Postgres storage for agent mailboxes, their daily send count, and the
//! received-mail outbox.

mod arrivals;
#[cfg(test)]
mod test;

use chrono::{DateTime, Duration, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use agent_mailbox_core::models::{
    AgentMailbox, IndexCursor, IndexedMessage, MailboxWalk, MessageDirection, ProviderMailboxId,
    ProviderMessageId, ProvisionedMailbox, SendReservation, WakeArrival,
};
use agent_mailbox_core::ports::{AgentDirectory, AgentMailboxRepository};

/// How long the daily cap counts a send.
const DAILY_WINDOW: Duration = Duration::hours(24);
/// Send rows older than this are deleted as new ones are counted.
const SEND_RETENTION: Duration = Duration::days(2);

/// A storage failure.
#[derive(Debug, thiserror::Error)]
pub enum PgAgentMailboxError {
    /// The database failed.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    /// A stored user id no longer parses.
    #[error("agent mailbox row has an unreadable user id")]
    CorruptUserId,
    /// A stored enum value no longer parses; the row was written by other code.
    #[error("agent mailbox row has an unreadable {0}")]
    Corrupt(&'static str),
}

/// Agent mailboxes in MacroDB.
#[derive(Clone)]
pub struct PgAgentMailboxRepository {
    pool: PgPool,
}

impl PgAgentMailboxRepository {
    /// Use this pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct MailboxRow {
    user_id: String,
    create_key: Uuid,
    provider_mailbox_id: Option<String>,
    address: Option<String>,
    ready: bool,
}

impl TryFrom<MailboxRow> for AgentMailbox {
    type Error = PgAgentMailboxError;

    fn try_from(row: MailboxRow) -> Result<Self, Self::Error> {
        let agent = MacroUserIdStr::parse_from_str(&row.user_id)
            .map_err(|_| PgAgentMailboxError::CorruptUserId)?
            .into_owned();
        let provider = row
            .provider_mailbox_id
            .zip(row.address)
            .map(|(id, address)| ProvisionedMailbox {
                id: ProviderMailboxId(id),
                address,
            });
        Ok(Self {
            agent,
            create_key: row.create_key,
            provider,
            ready: row.ready,
        })
    }
}

/// A row of the mailbox index.
struct IndexedRow {
    message_id: String,
    thread_id: Option<String>,
    direction: String,
    from_address: String,
    to_addresses: Vec<String>,
    cc_addresses: Vec<String>,
    subject: String,
    preview: String,
    text_body: Option<String>,
    at: DateTime<Utc>,
    injection_risk: String,
}

impl TryFrom<IndexedRow> for IndexedMessage {
    type Error = PgAgentMailboxError;

    fn try_from(row: IndexedRow) -> Result<Self, Self::Error> {
        Ok(Self {
            message_id: ProviderMessageId(row.message_id),
            thread_id: row.thread_id,
            direction: row
                .direction
                .parse::<MessageDirection>()
                .map_err(|_| PgAgentMailboxError::Corrupt("direction"))?,
            from: row.from_address,
            to: row.to_addresses,
            cc: row.cc_addresses,
            subject: row.subject,
            preview: row.preview,
            text_body: row.text_body,
            at: row.at,
            injection_risk: arrivals::risk_from_name(&row.injection_risk)?,
        })
    }
}

impl AgentMailboxRepository for PgAgentMailboxRepository {
    type Err = PgAgentMailboxError;

    #[tracing::instrument(skip_all, err)]
    async fn reserve(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
    ) -> Result<AgentMailbox, Self::Err> {
        sqlx::query!(
            r#"
            INSERT INTO agent_mailboxes (user_id, create_key)
            VALUES ($1, $2)
            ON CONFLICT (user_id) DO NOTHING
            "#,
            agent.as_ref(),
            create_key,
        )
        .execute(&self.pool)
        .await?;

        // A row a concurrent request reserved first wins; read whichever stands.
        let row = sqlx::query_as!(
            MailboxRow,
            r#"
            SELECT user_id, create_key, provider_mailbox_id, address, ready
            FROM agent_mailboxes
            WHERE user_id = $1
            "#,
            agent.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?;
        row.try_into()
    }

    #[tracing::instrument(skip_all, err)]
    async fn record_created(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
        mailbox: &ProvisionedMailbox,
    ) -> Result<bool, Self::Err> {
        let updated = sqlx::query!(
            r#"
            UPDATE agent_mailboxes
            SET provider_mailbox_id = $3, address = $4
            WHERE user_id = $1 AND create_key = $2
            "#,
            agent.as_ref(),
            create_key,
            mailbox.id.0,
            mailbox.address,
        )
        .execute(&self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    #[tracing::instrument(skip_all, err)]
    async fn mark_ready(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
    ) -> Result<bool, Self::Err> {
        let updated = sqlx::query!(
            r#"
            UPDATE agent_mailboxes
            SET ready = TRUE
            WHERE user_id = $1 AND create_key = $2 AND provider_mailbox_id IS NOT NULL
            "#,
            agent.as_ref(),
            create_key,
        )
        .execute(&self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    #[tracing::instrument(skip_all, err)]
    async fn mailbox(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<AgentMailbox>, Self::Err> {
        let row = sqlx::query_as!(
            MailboxRow,
            r#"
            SELECT user_id, create_key, provider_mailbox_id, address, ready
            FROM agent_mailboxes
            WHERE user_id = $1
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(AgentMailbox::try_from).transpose()
    }

    #[tracing::instrument(skip_all, err)]
    async fn delete_unchanged(
        &self,
        agent: &MacroUserIdStr<'_>,
        create_key: Uuid,
        provider_mailbox: Option<&ProviderMailboxId>,
    ) -> Result<bool, Self::Err> {
        let deleted = sqlx::query!(
            r#"
            DELETE FROM agent_mailboxes
            WHERE user_id = $1
              AND create_key = $2
              AND provider_mailbox_id IS NOT DISTINCT FROM $3
            "#,
            agent.as_ref(),
            create_key,
            provider_mailbox.map(|mailbox| mailbox.0.as_str()),
        )
        .execute(&self.pool)
        .await?;
        Ok(deleted.rows_affected() == 1)
    }

    /// Claims by pushing `index_walk_after` past the lease in the same
    /// statement, so another walker skips the mailbox until the lease runs
    /// out. Not traced: it runs on every replica every walker round, and each
    /// walk is spanned by the service.
    async fn claim_unwalked(&self, lease: Duration) -> Result<Option<MailboxWalk>, Self::Err> {
        let lease =
            sqlx::postgres::types::PgInterval::try_from(lease).map_err(sqlx::Error::Encode)?;
        let row = sqlx::query!(
            r#"
            UPDATE agent_mailboxes AS mailbox
            SET index_walk_after = now() + $1::interval
            FROM (
                SELECT user_id
                FROM agent_mailboxes
                WHERE index_walked_at IS NULL AND index_walk_after <= now()
                  AND ready AND provider_mailbox_id IS NOT NULL
                ORDER BY index_walk_after
                LIMIT 1
                FOR UPDATE SKIP LOCKED
            ) AS due
            WHERE mailbox.user_id = due.user_id
            RETURNING mailbox.user_id, mailbox.provider_mailbox_id AS "provider_mailbox_id!"
            "#,
            lease,
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(MailboxWalk {
                agent: MacroUserIdStr::parse_from_str(&row.user_id)
                    .map_err(|_| PgAgentMailboxError::CorruptUserId)?
                    .into_owned(),
                mailbox: ProviderMailboxId(row.provider_mailbox_id),
            })
        })
        .transpose()
    }

    /// Only while the row still has the walked provider mailbox.
    #[tracing::instrument(skip_all, err)]
    async fn record_walked(&self, walk: &MailboxWalk) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE agent_mailboxes
            SET index_walked_at = now()
            WHERE user_id = $1 AND provider_mailbox_id = $2
            "#,
            walk.agent.as_ref(),
            walk.mailbox.0,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn wake_arrivals(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
        limit: u8,
    ) -> Result<Vec<WakeArrival>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT event_id AS "event_id!", message_id, at AS received_at, injection_risk
            FROM agent_mailbox_messages
            WHERE user_id = $1
              AND disposition IN ('wake', 'high_risk')
              AND ($2::uuid IS NULL OR event_id > $2)
            ORDER BY event_id
            LIMIT $3
            "#,
            agent.as_ref(),
            after,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(WakeArrival {
                    event_id: row.event_id,
                    message_id: ProviderMessageId(row.message_id),
                    received_at: row.received_at,
                    injection_risk: arrivals::risk_from_name(&row.injection_risk)?,
                })
            })
            .collect()
    }

    /// Refreshes the content of a message already indexed; its wake, and
    /// whether it was received or sent, stay as they are.
    #[tracing::instrument(skip_all, err)]
    async fn index_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        mailbox: &ProviderMailboxId,
        message: &IndexedMessage,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            INSERT INTO agent_mailbox_messages (
                provider_mailbox_id, message_id, user_id, direction, thread_id,
                from_address, to_addresses, cc_addresses, subject, preview, text_body, at,
                injection_risk
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
            ON CONFLICT (provider_mailbox_id, message_id) DO UPDATE
            SET thread_id = EXCLUDED.thread_id,
                from_address = EXCLUDED.from_address,
                to_addresses = EXCLUDED.to_addresses,
                cc_addresses = EXCLUDED.cc_addresses,
                subject = EXCLUDED.subject,
                preview = EXCLUDED.preview,
                text_body = COALESCE(EXCLUDED.text_body, agent_mailbox_messages.text_body),
                at = EXCLUDED.at
            "#,
            mailbox.0,
            message.message_id.0,
            agent.as_ref(),
            message.direction.as_ref(),
            message.thread_id,
            message.from,
            &message.to,
            &message.cc,
            message.subject,
            message.preview,
            message.text_body,
            message.at,
            arrivals::risk_name(message.injection_risk),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn indexed_messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&IndexCursor>,
        limit: u8,
    ) -> Result<Vec<IndexedMessage>, Self::Err> {
        let rows = sqlx::query_as!(
            IndexedRow,
            r#"
            SELECT message_id, thread_id, direction, from_address, to_addresses,
                cc_addresses, subject, preview, NULL::text AS text_body, at, injection_risk
            FROM agent_mailbox_messages
            WHERE user_id = $1
              AND ($2::timestamptz IS NULL OR (at, message_id) < ($2, $3))
            ORDER BY at DESC, message_id DESC
            LIMIT $4
            "#,
            agent.as_ref(),
            after.map(|cursor| cursor.at),
            after.map(|cursor| cursor.message_id.0.as_str()),
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(IndexedMessage::try_from).collect()
    }

    #[tracing::instrument(skip_all, err)]
    async fn indexed_message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message: &ProviderMessageId,
    ) -> Result<Option<IndexedMessage>, Self::Err> {
        let row = sqlx::query_as!(
            IndexedRow,
            r#"
            SELECT message_id, thread_id, direction, from_address, to_addresses,
                cc_addresses, subject, preview, text_body, at, injection_risk
            FROM agent_mailbox_messages
            WHERE user_id = $1 AND message_id = $2
            "#,
            agent.as_ref(),
            message.0,
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(IndexedMessage::try_from).transpose()
    }

    /// Counts under the mailbox row's lock, so concurrent sends never pass
    /// the cap together.
    #[tracing::instrument(skip_all, fields(outcome), err)]
    async fn reserve_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        per_day: u32,
        now: DateTime<Utc>,
    ) -> Result<SendReservation, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!(
            "SELECT user_id FROM agent_mailboxes WHERE user_id = $1 FOR UPDATE",
            agent.as_ref()
        )
        .fetch_one(&mut *transaction)
        .await?;

        let counted_at = sqlx::query_scalar!(
            r#"
            SELECT created_at FROM agent_mailbox_sends
            WHERE user_id = $1 AND idempotency_key = $2
            "#,
            agent.as_ref(),
            idempotency_key,
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if let Some(counted_at) = counted_at {
            // The provider replays a key for a day; past that a retry could
            // send twice.
            if counted_at <= now - DAILY_WINDOW {
                tracing::Span::current().record("outcome", "expired");
                return Ok(SendReservation::KeyExpired);
            }
            tracing::Span::current().record("outcome", "retry");
            return Ok(SendReservation::Proceed);
        }

        let window_start = now - DAILY_WINDOW;
        let counted = sqlx::query!(
            r#"
            SELECT count(*) AS "count!", min(created_at) AS oldest
            FROM agent_mailbox_sends
            WHERE user_id = $1 AND created_at > $2
            "#,
            agent.as_ref(),
            window_start,
        )
        .fetch_one(&mut *transaction)
        .await?;
        if counted.count >= i64::from(per_day) {
            tracing::Span::current().record("outcome", "limit");
            let oldest = counted.oldest.unwrap_or(now);
            return Ok(SendReservation::LimitReached {
                retry_at: oldest + DAILY_WINDOW,
            });
        }

        sqlx::query!(
            r#"
            INSERT INTO agent_mailbox_sends (user_id, idempotency_key, created_at)
            VALUES ($1, $2, $3)
            "#,
            agent.as_ref(),
            idempotency_key,
            now,
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            "DELETE FROM agent_mailbox_sends WHERE user_id = $1 AND created_at < $2",
            agent.as_ref(),
            now - SEND_RETENTION,
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;

        tracing::Span::current().record("outcome", "counted");
        Ok(SendReservation::Proceed)
    }
}

/// Seated agent teammates, read from `"User"` and `team_agents`.
#[derive(Clone)]
pub struct PgAgentDirectory {
    pool: PgPool,
}

impl PgAgentDirectory {
    /// Use this pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl AgentDirectory for PgAgentDirectory {
    type Err = sqlx::Error;

    #[tracing::instrument(skip_all, err)]
    async fn agent_name(&self, user: &MacroUserIdStr<'_>) -> Result<Option<String>, Self::Err> {
        let name = sqlx::query_scalar!(
            r#"
            SELECT COALESCE(account.name, '') AS "name!"
            FROM "User" AS account
            JOIN team_agents AS seat ON seat.user_id = account.id
            WHERE account.id = $1 AND account."isAgent"
            "#,
            user.as_ref()
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(name)
    }
}
