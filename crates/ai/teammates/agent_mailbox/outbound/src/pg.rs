//! Postgres storage for agent mailboxes, their send counts and queued
//! sends, the received-mail outbox, and snapshots of mail for channel cards.

mod addresses;
mod arrivals;
mod expectations;
mod snapshots;
#[cfg(test)]
mod test;

use chrono::{DateTime, Duration, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use agent_mailbox_core::expectations::MailExpectation;
use agent_mailbox_core::models::{
    AgentMailbox, CancelQueued, CapUse, DueSend, IndexCursor, IndexedMessage, MailboxWalk,
    MessageDirection, OutgoingMessage, ProviderMailboxId, ProviderMessageId, ProvisionAttempt,
    ProvisionFailure, ProvisionedMailbox, QueueEntry, QueueUse, QueuedMessage, QueuedSend,
    ReplyMessage, SendCaps, SendFailure, SendLimits, SendOutcome, SendRecord, SendReservation,
    SendState, SentMessage, WakeArrival,
};
use agent_mailbox_core::ports::{AgentDirectory, AgentMailboxRepository};

pub use arrivals::PgArrivalOutbox;
pub use snapshots::PgMailSnapshots;

/// How long the hourly cap counts a send.
const HOURLY_WINDOW: Duration = Duration::hours(1);
/// How long the daily cap counts a send.
const DAILY_WINDOW: Duration = Duration::hours(24);
/// The wait before the second attempt to make a mailbox; it doubles each
/// time.
const FIRST_RETRY_SECONDS: f64 = 30.0;
/// The longest wait between attempts to make a mailbox.
const MAX_RETRY_SECONDS: f64 = 3600.0;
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
    /// The agent's teammate event could not be written.
    #[error(transparent)]
    TeammateEvent(#[from] teammate_events::domain::error::TeammateEventError),
    /// Provider ids too long for a teammate event's dedupe key.
    #[error(transparent)]
    DedupeKey(#[from] teammate_events::domain::models::InvalidDedupeKey),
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
    send_state: Option<String>,
    send_at: Option<DateTime<Utc>>,
}

fn send_state_from_name(name: &str) -> Result<SendState, PgAgentMailboxError> {
    name.parse::<SendState>()
        .map_err(|_| PgAgentMailboxError::Corrupt("send state"))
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
            send_state: row
                .send_state
                .as_deref()
                .map(send_state_from_name)
                .transpose()?,
            send_at: row.send_at,
        })
    }
}

/// A row a send key names: what a retry under the key answers.
struct SendRow {
    message_id: String,
    thread_id: Option<String>,
    send_state: Option<String>,
    send_at: Option<DateTime<Utc>>,
}

impl TryFrom<SendRow> for SendRecord {
    type Error = PgAgentMailboxError;

    fn try_from(row: SendRow) -> Result<Self, Self::Error> {
        let state = row
            .send_state
            .as_deref()
            .map(send_state_from_name)
            .transpose()?
            .ok_or(PgAgentMailboxError::Corrupt("send state"))?;
        let id = ProviderMessageId(row.message_id);
        match state {
            SendState::Sent => Ok(Self::Outcome(SendOutcome::Sent(SentMessage {
                id,
                thread_id: row.thread_id,
            }))),
            // Being sent is still queued to whoever sent it: it goes out
            // under the same key, by its lease's end at the latest.
            SendState::Queued | SendState::Sending => {
                let send_at = row
                    .send_at
                    .ok_or(PgAgentMailboxError::Corrupt("queued send time"))?;
                Ok(Self::Outcome(SendOutcome::Queued(QueuedSend {
                    id,
                    send_at,
                })))
            }
            SendState::Failed => Ok(Self::Failed),
        }
    }
}

/// A queued send the relay claimed.
struct DueRow {
    user_id: String,
    provider_mailbox_id: String,
    message_id: String,
    send_key: Uuid,
    send_attempts: i32,
    reply_to: Option<String>,
    to_addresses: Vec<String>,
    cc_addresses: Vec<String>,
    subject: String,
    text_body: Option<String>,
}

impl TryFrom<DueRow> for DueSend {
    type Error = PgAgentMailboxError;

    fn try_from(row: DueRow) -> Result<Self, Self::Error> {
        let text_body = row
            .text_body
            .ok_or(PgAgentMailboxError::Corrupt("queued send body"))?;
        let message = match row.reply_to {
            Some(reply_to) => QueuedMessage::Reply {
                message: ProviderMessageId(reply_to),
                reply: ReplyMessage { text_body },
            },
            None => QueuedMessage::New(OutgoingMessage {
                to: row.to_addresses,
                cc: row.cc_addresses,
                subject: row.subject,
                text_body,
            }),
        };
        Ok(Self {
            agent: MacroUserIdStr::parse_from_str(&row.user_id)
                .map_err(|_| PgAgentMailboxError::CorruptUserId)?
                .into_owned(),
            mailbox: ProviderMailboxId(row.provider_mailbox_id),
            id: ProviderMessageId(row.message_id),
            send_key: row.send_key,
            attempts: u32::try_from(row.send_attempts)
                .map_err(|_| PgAgentMailboxError::Corrupt("send attempts"))?,
            message,
        })
    }
}

/// When a window holding `counted` (oldest first, all inside it) fits one
/// more of at most `limit` sends: now (`None`) while it holds fewer, else
/// once all but `limit - 1` of them have left it.
fn fits_again_at(counted: &[DateTime<Utc>], limit: u32, window: Duration) -> Option<DateTime<Utc>> {
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let leaving = counted.len().checked_sub(limit)?;
    counted.get(leaving).map(|counted_at| *counted_at + window)
}

/// The use of a window holding `counted` (oldest first).
fn cap_use(counted: &[DateTime<Utc>], limit: u32, window: Duration) -> CapUse {
    CapUse {
        used: u32::try_from(counted.len()).unwrap_or(u32::MAX),
        limit,
        resets_at: counted.first().map(|counted_at| *counted_at + window),
    }
}

/// The sends counted in the 24 hours before `now`, oldest first, and of
/// them those in the hour before it.
async fn counted_sends(
    executor: &mut sqlx::PgConnection,
    agent: &MacroUserIdStr<'_>,
    now: DateTime<Utc>,
) -> Result<(Vec<DateTime<Utc>>, Vec<DateTime<Utc>>), sqlx::Error> {
    let day = sqlx::query_scalar!(
        r#"
        SELECT created_at FROM agent_mailbox_sends
        WHERE user_id = $1 AND created_at > $2
        ORDER BY created_at
        "#,
        agent.as_ref(),
        now - DAILY_WINDOW,
    )
    .fetch_all(executor)
    .await?;
    let hour_start = now - HOURLY_WINDOW;
    let hour = day
        .iter()
        .copied()
        .filter(|counted_at| *counted_at > hour_start)
        .collect();
    Ok((day, hour))
}

/// The send a key names in the agent's mailbox, if any.
async fn send_row(
    executor: &mut sqlx::PgConnection,
    agent: &MacroUserIdStr<'_>,
    send_key: Uuid,
) -> Result<Option<SendRecord>, PgAgentMailboxError> {
    let row = sqlx::query_as!(
        SendRow,
        r#"
        SELECT message_id, thread_id, send_state, send_at
        FROM agent_mailbox_messages
        WHERE user_id = $1 AND send_key = $2
        "#,
        agent.as_ref(),
        send_key,
    )
    .fetch_optional(executor)
    .await?;
    row.map(SendRecord::try_from).transpose()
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
            SELECT event_id AS "event_id!", message_id, at AS received_at, injection_risk,
                expected_from_domain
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
                    expected_from_domain: arrivals::expected_domain(row.expected_from_domain)?,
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
        send_key: Option<Uuid>,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            INSERT INTO agent_mailbox_messages (
                provider_mailbox_id, message_id, user_id, direction, thread_id,
                from_address, to_addresses, cc_addresses, subject, preview, text_body, at,
                injection_risk, send_state, send_key
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
            ON CONFLICT (provider_mailbox_id, message_id) DO UPDATE
            SET thread_id = EXCLUDED.thread_id,
                from_address = EXCLUDED.from_address,
                to_addresses = EXCLUDED.to_addresses,
                cc_addresses = EXCLUDED.cc_addresses,
                subject = EXCLUDED.subject,
                preview = EXCLUDED.preview,
                text_body = COALESCE(EXCLUDED.text_body, agent_mailbox_messages.text_body),
                at = EXCLUDED.at,
                send_state = COALESCE(EXCLUDED.send_state, agent_mailbox_messages.send_state),
                send_key = COALESCE(agent_mailbox_messages.send_key, EXCLUDED.send_key)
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
            message.send_state.as_ref().map(AsRef::<str>::as_ref),
            send_key,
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
        // Two statements, so the cursor is always an index condition: one
        // shape with an optional cursor plans as a filter once Postgres
        // switches to a generic plan, and rescans from the newest message.
        let rows = match after {
            None => {
                sqlx::query_as!(
                    IndexedRow,
                    r#"
                    SELECT message_id, thread_id, direction, from_address, to_addresses,
                        cc_addresses, subject, preview, NULL::text AS text_body, at,
                        injection_risk, send_state, send_at
                    FROM agent_mailbox_messages
                    WHERE user_id = $1
                    ORDER BY at DESC, message_id DESC
                    LIMIT $2
                    "#,
                    agent.as_ref(),
                    i64::from(limit),
                )
                .fetch_all(&self.pool)
                .await?
            }
            Some(cursor) => {
                sqlx::query_as!(
                    IndexedRow,
                    r#"
                    SELECT message_id, thread_id, direction, from_address, to_addresses,
                        cc_addresses, subject, preview, NULL::text AS text_body, at,
                        injection_risk, send_state, send_at
                    FROM agent_mailbox_messages
                    WHERE user_id = $1 AND (at, message_id) < ($2, $3)
                    ORDER BY at DESC, message_id DESC
                    LIMIT $4
                    "#,
                    agent.as_ref(),
                    cursor.at,
                    cursor.message_id.0.as_str(),
                    i64::from(limit),
                )
                .fetch_all(&self.pool)
                .await?
            }
        };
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
                cc_addresses, subject, preview, text_body, at, injection_risk,
                send_state, send_at
            FROM agent_mailbox_messages
            WHERE provider_mailbox_id = (
                    SELECT provider_mailbox_id FROM agent_mailboxes WHERE user_id = $1
                )
              AND message_id = $2
              AND user_id = $1
            "#,
            agent.as_ref(),
            message.0,
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(IndexedMessage::try_from).transpose()
    }

    /// Claims by upserting the agent's provisioning row with its retry put
    /// past the lease in the same statement: a replica claiming next waits on
    /// the row, then finds it not due.
    #[tracing::instrument(skip_all, fields(claimed = tracing::field::Empty), err)]
    async fn claim_provisioning(
        &self,
        limit: u8,
        lease: Duration,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let lease =
            sqlx::postgres::types::PgInterval::try_from(lease).map_err(sqlx::Error::Encode)?;
        let rows = sqlx::query_scalar!(
            r#"
            INSERT INTO agent_mailbox_provisioning (user_id, retry_after)
            SELECT seat.user_id, now() + $2::interval
            FROM team_agents AS seat
            JOIN "User" AS account ON account.id = seat.user_id AND account."isAgent"
            LEFT JOIN agent_mailboxes AS mailbox ON mailbox.user_id = seat.user_id
            LEFT JOIN agent_mailbox_provisioning AS attempt ON attempt.user_id = seat.user_id
            WHERE (mailbox.user_id IS NULL OR NOT mailbox.ready)
              AND (attempt.user_id IS NULL OR attempt.retry_after <= now())
            ORDER BY attempt.retry_after NULLS FIRST
            LIMIT $1
            ON CONFLICT (user_id) DO UPDATE SET retry_after = EXCLUDED.retry_after
            WHERE agent_mailbox_provisioning.retry_after <= now()
            RETURNING user_id
            "#,
            i64::from(limit),
            lease,
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("claimed", rows.len());
        rows.iter()
            .map(|user_id| {
                MacroUserIdStr::parse_from_str(user_id)
                    .map(CowLike::into_owned)
                    .map_err(|_| PgAgentMailboxError::CorruptUserId)
            })
            .collect()
    }

    #[tracing::instrument(skip_all, err)]
    async fn record_provision_failure(
        &self,
        agent: &MacroUserIdStr<'_>,
        failure: ProvisionFailure,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            INSERT INTO agent_mailbox_provisioning (user_id, attempts, retry_after, last_failure)
            VALUES ($1, 1, now() + make_interval(secs => $3), $2)
            ON CONFLICT (user_id) DO UPDATE
            SET attempts = agent_mailbox_provisioning.attempts + 1,
                last_failure = EXCLUDED.last_failure,
                retry_after = now() + make_interval(secs => LEAST(
                    $4,
                    $3 * power(2, LEAST(agent_mailbox_provisioning.attempts, 12))
                ))
            "#,
            agent.as_ref(),
            failure.as_ref(),
            FIRST_RETRY_SECONDS,
            MAX_RETRY_SECONDS,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn clear_provisioning(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        sqlx::query!(
            "DELETE FROM agent_mailbox_provisioning WHERE user_id = $1",
            agent.as_ref(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn provision_attempt(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProvisionAttempt>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT attempts, retry_after, last_failure AS "last_failure!"
            FROM agent_mailbox_provisioning
            WHERE user_id = $1 AND last_failure IS NOT NULL
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(ProvisionAttempt {
                failure: row
                    .last_failure
                    .parse()
                    .map_err(|_| PgAgentMailboxError::Corrupt("provision failure"))?,
                attempts: u32::try_from(row.attempts)
                    .map_err(|_| PgAgentMailboxError::Corrupt("provision attempts"))?,
                retry_at: row.retry_after,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip_all, fields(found = tracing::field::Empty), err)]
    async fn unseated(&self, limit: u8) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let rows = sqlx::query_scalar!(
            r#"
            SELECT mailbox.user_id
            FROM agent_mailboxes AS mailbox
            WHERE NOT EXISTS (
                SELECT 1
                FROM team_agents AS seat
                JOIN "User" AS account ON account.id = seat.user_id AND account."isAgent"
                WHERE seat.user_id = mailbox.user_id
            )
            ORDER BY mailbox.created_at
            LIMIT $1
            "#,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("found", rows.len());
        rows.iter()
            .map(|user_id| {
                MacroUserIdStr::parse_from_str(user_id)
                    .map(CowLike::into_owned)
                    .map_err(|_| PgAgentMailboxError::CorruptUserId)
            })
            .collect()
    }

    #[tracing::instrument(skip_all, err)]
    async fn recorded_mailboxes(
        &self,
    ) -> Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT provider_mailbox_id AS "provider_mailbox_id!", user_id
            FROM agent_mailboxes
            WHERE provider_mailbox_id IS NOT NULL
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let agent = MacroUserIdStr::parse_from_str(&row.user_id)
                    .map(CowLike::into_owned)
                    .map_err(|_| PgAgentMailboxError::CorruptUserId)?;
                Ok((ProviderMailboxId(row.provider_mailbox_id), agent))
            })
            .collect()
    }

    /// Counts under the mailbox row's lock, so concurrent sends never pass
    /// a cap together.
    #[tracing::instrument(skip_all, fields(outcome), err)]
    async fn reserve_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        idempotency_key: Uuid,
        limits: SendLimits,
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

        // No send is counted while either cap is full, so once both windows
        // have let enough sends go, both fit.
        let (day, hour) = counted_sends(&mut transaction, agent, now).await?;
        let retry_at = [
            fits_again_at(&hour, limits.per_hour, HOURLY_WINDOW),
            fits_again_at(&day, limits.per_day, DAILY_WINDOW),
        ]
        .into_iter()
        .flatten()
        .max();
        if let Some(retry_at) = retry_at {
            tracing::Span::current().record("outcome", "limit");
            return Ok(SendReservation::LimitReached { retry_at });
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

    #[tracing::instrument(skip_all, err)]
    async fn send_by_key(
        &self,
        agent: &MacroUserIdStr<'_>,
        send_key: Uuid,
    ) -> Result<Option<SendRecord>, Self::Err> {
        let mut connection = self.pool.acquire().await?;
        send_row(&mut connection, agent, send_key).await
    }

    /// Queues under the mailbox row's lock, so concurrent sends never pass
    /// the queue's cap together. A row the key already names (a retry, or a
    /// send indexed meanwhile) is answered as it stands.
    #[tracing::instrument(skip_all, fields(outcome), err)]
    async fn queue_send(
        &self,
        agent: &MacroUserIdStr<'_>,
        mailbox: &ProviderMailboxId,
        entry: &QueueEntry,
        queue_limit: u32,
    ) -> Result<Option<SendRecord>, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!(
            "SELECT user_id FROM agent_mailboxes WHERE user_id = $1 FOR UPDATE",
            agent.as_ref()
        )
        .fetch_one(&mut *transaction)
        .await?;

        if let Some(existing) = send_row(&mut transaction, agent, entry.send_key).await? {
            tracing::Span::current().record("outcome", "retry");
            return Ok(Some(existing));
        }

        let queued = sqlx::query_scalar!(
            r#"
            SELECT count(*) AS "count!" FROM agent_mailbox_messages
            WHERE user_id = $1 AND send_state IN ('queued', 'sending')
            "#,
            agent.as_ref(),
        )
        .fetch_one(&mut *transaction)
        .await?;
        if queued >= i64::from(queue_limit) {
            tracing::Span::current().record("outcome", "full");
            return Ok(None);
        }

        let message = &entry.message;
        let row = sqlx::query_as!(
            SendRow,
            r#"
            INSERT INTO agent_mailbox_messages (
                provider_mailbox_id, message_id, user_id, direction, thread_id,
                from_address, to_addresses, cc_addresses, subject, preview, text_body, at,
                injection_risk, send_state, send_at, send_key, reply_to
            )
            VALUES ($1, $2, $3, 'outbound', $4, $5, $6, $7, $8, $9, $10, $11, 'none', 'queued',
                $12, $13, $14)
            ON CONFLICT (user_id, send_key) WHERE send_key IS NOT NULL DO UPDATE
            SET send_key = agent_mailbox_messages.send_key
            RETURNING message_id, thread_id, send_state, send_at
            "#,
            mailbox.0,
            message.message_id.0,
            agent.as_ref(),
            message.thread_id,
            message.from,
            &message.to,
            &message.cc,
            message.subject,
            message.preview,
            message.text_body,
            message.at,
            message.send_at,
            entry.send_key,
            entry.reply_to.as_ref().map(|reply_to| reply_to.0.as_str()),
        )
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;

        tracing::Span::current().record("outcome", "queued");
        SendRecord::try_from(row).map(Some)
    }

    /// Claims by marking each `sending` and pushing `send_at` past the lease
    /// in the same statement, so a replica that claims next skips these until
    /// the lease runs out; one still `sending` then (its relay stopped) is
    /// claimed again, and goes out under its stored key, so never twice. Not
    /// traced: it runs every two seconds on every replica, and each send it
    /// claims runs in a span of its own.
    async fn claim_due_sends(
        &self,
        limit: u16,
        lease: Duration,
    ) -> Result<Vec<DueSend>, Self::Err> {
        let lease_seconds = lease.num_milliseconds() as f64 / 1000.0;
        let rows = sqlx::query_as!(
            DueRow,
            r#"
            UPDATE agent_mailbox_messages AS mail
            SET send_state = 'sending', send_at = now() + make_interval(secs => $2)
            FROM (
                SELECT provider_mailbox_id, message_id
                FROM agent_mailbox_messages
                WHERE send_state IN ('queued', 'sending') AND send_at <= now()
                ORDER BY send_at
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            ) AS due
            WHERE mail.provider_mailbox_id = due.provider_mailbox_id
              AND mail.message_id = due.message_id
            RETURNING mail.user_id, mail.provider_mailbox_id, mail.message_id,
                mail.send_key AS "send_key!", mail.send_attempts, mail.reply_to,
                mail.to_addresses, mail.cc_addresses, mail.subject, mail.text_body
            "#,
            i64::from(limit),
            lease_seconds,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(DueSend::try_from).collect()
    }

    /// A walk may have indexed the sent message under the provider's id
    /// first; that row gives way to the queued one, which keeps its key.
    #[tracing::instrument(skip_all, err)]
    async fn mark_queued_sent(
        &self,
        due: &DueSend,
        sent: &SentMessage,
        sent_at: DateTime<Utc>,
    ) -> Result<bool, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let still_sending = sqlx::query_scalar!(
            r#"
            SELECT message_id FROM agent_mailbox_messages
            WHERE provider_mailbox_id = $1 AND message_id = $2 AND send_state = 'sending'
            FOR UPDATE
            "#,
            due.mailbox.0,
            due.id.0,
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if still_sending.is_none() {
            return Ok(false);
        }

        sqlx::query!(
            r#"
            DELETE FROM agent_mailbox_messages
            WHERE provider_mailbox_id = $1 AND message_id = $2
              AND send_key IS DISTINCT FROM $3
            "#,
            due.mailbox.0,
            sent.id.0,
            due.send_key,
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            r#"
            UPDATE agent_mailbox_messages
            SET message_id = $3,
                thread_id = COALESCE($4, thread_id),
                at = $5,
                send_state = 'sent',
                send_at = NULL,
                send_error = NULL
            WHERE provider_mailbox_id = $1 AND message_id = $2
            "#,
            due.mailbox.0,
            due.id.0,
            sent.id.0,
            sent.thread_id,
            sent_at,
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip_all, err)]
    async fn reschedule_queued(
        &self,
        due: &DueSend,
        send_at: DateTime<Utc>,
        attempts: u32,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE agent_mailbox_messages
            SET send_state = 'queued', send_at = $3, send_attempts = $4
            WHERE provider_mailbox_id = $1 AND message_id = $2 AND send_state = 'sending'
            "#,
            due.mailbox.0,
            due.id.0,
            send_at,
            i32::try_from(attempts).unwrap_or(i32::MAX),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn fail_queued(&self, due: &DueSend, failure: SendFailure) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE agent_mailbox_messages
            SET send_state = 'failed', send_at = NULL, send_error = $3
            WHERE provider_mailbox_id = $1 AND message_id = $2 AND send_state = 'sending'
            "#,
            due.mailbox.0,
            due.id.0,
            failure.as_ref(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Deletes only a row still `queued`; one the relay claimed is
    /// `sending` and stays.
    #[tracing::instrument(skip_all, err)]
    async fn cancel_queued(
        &self,
        agent: &MacroUserIdStr<'_>,
        queued: &ProviderMessageId,
    ) -> Result<CancelQueued, Self::Err> {
        let deleted = sqlx::query!(
            r#"
            DELETE FROM agent_mailbox_messages
            WHERE user_id = $1 AND message_id = $2 AND send_state = 'queued'
            "#,
            agent.as_ref(),
            queued.0,
        )
        .execute(&self.pool)
        .await?;
        if deleted.rows_affected() == 1 {
            return Ok(CancelQueued::Cancelled);
        }

        let state = sqlx::query_scalar!(
            r#"
            SELECT send_state FROM agent_mailbox_messages
            WHERE user_id = $1 AND message_id = $2
            "#,
            agent.as_ref(),
            queued.0,
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        match state.as_deref().map(send_state_from_name).transpose()? {
            Some(SendState::Sending) => Ok(CancelQueued::InProgress),
            Some(SendState::Queued | SendState::Sent | SendState::Failed) | None => {
                Ok(CancelQueued::NotQueued)
            }
        }
    }

    #[tracing::instrument(skip_all, err)]
    async fn expect_mail(
        &self,
        agent: &MacroUserIdStr<'_>,
        expectation: &MailExpectation,
        max_open: u32,
    ) -> Result<Option<DateTime<Utc>>, Self::Err> {
        self.record_expectation(agent, expectation, max_open).await
    }

    #[tracing::instrument(skip_all, err)]
    async fn send_caps(
        &self,
        agent: &MacroUserIdStr<'_>,
        limits: SendLimits,
        queue_limit: u32,
        now: DateTime<Utc>,
    ) -> Result<SendCaps, Self::Err> {
        let mut connection = self.pool.acquire().await?;
        let (day, hour) = counted_sends(&mut connection, agent, now).await?;
        let queued = sqlx::query_scalar!(
            r#"
            SELECT count(*) AS "count!" FROM agent_mailbox_messages
            WHERE user_id = $1 AND send_state IN ('queued', 'sending')
            "#,
            agent.as_ref(),
        )
        .fetch_one(&mut *connection)
        .await?;
        Ok(SendCaps {
            hour: cap_use(&hour, limits.per_hour, HOURLY_WINDOW),
            day: cap_use(&day, limits.per_day, DAILY_WINDOW),
            queued: QueueUse {
                count: u32::try_from(queued)
                    .map_err(|_| PgAgentMailboxError::Corrupt("queued send count"))?,
                limit: queue_limit,
            },
        })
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
