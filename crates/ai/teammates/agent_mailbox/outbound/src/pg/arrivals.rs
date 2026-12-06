//! The received-mail outbox: the event columns of `agent_mailbox_messages`,
//! written with the agent's `mail.received` teammate event.

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgConnection;
use teammate_events::domain::event::{MailReceived, TeammateEvent};
use teammate_events::domain::models::{DedupeKey, Emitted};
use teammate_events::domain::ports::TeammateEventWriter;
use uuid::Uuid;

use super::{MailboxRow, PgAgentMailboxError, PgAgentMailboxRepository};
use agent_mailbox_core::expectations::{ExpectedDomain, MailExpectation};
use agent_mailbox_core::models::{
    AgentMailbox, Disposition, IndexedMessage, InjectionRisk, ProviderMailboxId, ProviderMessageId,
    ReceivedMail, UnpublishedMail,
};
use agent_mailbox_core::ports::ArrivalOutbox;

#[cfg(test)]
mod test;

/// The longest a failed publish waits before its next attempt.
const MAX_RETRY_DELAY_SECONDS: f64 = 3600.0;

/// The arrivals outbox in MacroDB: received mail in `agent_mailbox_messages`
/// and, for mail the agent hears of, its `mail.received` teammate event
/// (which asks for the agent's computer to wake), in one transaction.
#[derive(Clone)]
pub struct PgArrivalOutbox<Events> {
    repository: PgAgentMailboxRepository,
    events: Events,
}

impl<Events> PgArrivalOutbox<Events> {
    /// Record into `repository`'s database, emitting through `events`.
    pub fn new(repository: PgAgentMailboxRepository, events: Events) -> Self {
        Self { repository, events }
    }
}

/// The teammate event's idempotency key: one event per received message.
fn dedupe_key(mail: &ReceivedMail) -> Result<DedupeKey, PgAgentMailboxError> {
    Ok(DedupeKey::new(format!(
        "mail.received:{}:{}",
        mail.mailbox.0, mail.message.0
    ))?)
}

struct ReceivedRow {
    provider_mailbox_id: String,
    message_id: String,
    user_id: String,
    event_id: Uuid,
    received_at: DateTime<Utc>,
    injection_risk: String,
    disposition: String,
    expected_from_domain: Option<String>,
    traceparent: Option<String>,
}

impl TryFrom<ReceivedRow> for UnpublishedMail {
    type Error = PgAgentMailboxError;

    fn try_from(row: ReceivedRow) -> Result<Self, Self::Error> {
        let injection_risk = risk_from_name(&row.injection_risk)?;
        Ok(Self {
            mail: ReceivedMail {
                mailbox: ProviderMailboxId(row.provider_mailbox_id),
                message: ProviderMessageId(row.message_id),
                agent: MacroUserIdStr::parse_from_str(&row.user_id)
                    .map_err(|_| PgAgentMailboxError::CorruptUserId)?
                    .into_owned(),
                received_at: row.received_at,
                injection_risk,
                disposition: row
                    .disposition
                    .parse::<Disposition>()
                    .map_err(|_| PgAgentMailboxError::Corrupt("disposition"))?,
                expected_from_domain: expected_domain(row.expected_from_domain)?,
                traceparent: row.traceparent,
            },
            event_id: row.event_id,
        })
    }
}

/// A stored expectation's domain on received mail.
pub(super) fn expected_domain(
    stored: Option<String>,
) -> Result<Option<ExpectedDomain>, PgAgentMailboxError> {
    stored
        .map(|domain| {
            ExpectedDomain::parse(&domain)
                .map_err(|_| PgAgentMailboxError::Corrupt("expected domain"))
        })
        .transpose()
}

/// A stored verdict.
pub(super) fn risk_from_name(name: &str) -> Result<InjectionRisk, PgAgentMailboxError> {
    match name {
        "none" => Ok(InjectionRisk::None),
        "low" => Ok(InjectionRisk::Low),
        "medium" => Ok(InjectionRisk::Medium),
        "high" => Ok(InjectionRisk::High),
        _ => Err(PgAgentMailboxError::Corrupt("injection risk")),
    }
}

/// The stored name of a verdict.
pub(super) fn risk_name(risk: InjectionRisk) -> &'static str {
    match risk {
        InjectionRisk::None => "none",
        InjectionRisk::Low => "low",
        InjectionRisk::Medium => "medium",
        InjectionRisk::High => "high",
    }
}

impl<Events> ArrivalOutbox for PgArrivalOutbox<Events>
where
    Events: TeammateEventWriter<PgConnection> + 'static,
{
    type Err = PgAgentMailboxError;

    #[tracing::instrument(skip_all, err)]
    async fn mailbox_by_provider(
        &self,
        mailbox: &ProviderMailboxId,
    ) -> Result<Option<AgentMailbox>, Self::Err> {
        let row = sqlx::query_as!(
            MailboxRow,
            r#"
            SELECT user_id, create_key, provider_mailbox_id, address, ready
            FROM agent_mailboxes
            WHERE provider_mailbox_id = $1 AND ready
            "#,
            mailbox.0,
        )
        .fetch_optional(&self.repository.pool)
        .await?;
        row.map(AgentMailbox::try_from).transpose()
    }

    #[tracing::instrument(skip_all, err)]
    async fn open_expectations(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Vec<MailExpectation>, Self::Err> {
        self.repository.expectations_open(agent).await
    }

    /// Indexes the message, with its teammate event when the agent hears of
    /// it. A message a walk indexed first gets its event here; one the
    /// webhook recorded before is left as it is, and counts as a repeat.
    ///
    /// The event comes first: it takes the agent's event head row lock
    /// (before the computer's row, for the wake) and holds it to commit, so
    /// the event ids of the mail an agent hears of are made, and committed,
    /// one after another, and the agent's catch-up cursor never passes mail
    /// that commits late. A repeat rolls the event back with the rest.
    #[tracing::instrument(skip_all, err)]
    async fn record_received(
        &self,
        mail: &ReceivedMail,
        message: &IndexedMessage,
    ) -> Result<bool, Self::Err> {
        let mut transaction = self.repository.pool.begin().await?;
        if mail.disposition.tells_agent() {
            let event = TeammateEvent::MailReceived(MailReceived {
                provider_mailbox_id: mail.mailbox.0.clone(),
                message_id: mail.message.0.clone(),
            });
            let emitted = self
                .events
                .emit(
                    &mut transaction,
                    &mail.agent,
                    &event,
                    &dedupe_key(mail)?,
                    mail.traceparent.as_deref(),
                )
                .await?;
            if emitted == Emitted::Duplicate {
                return Ok(false);
            }
        }
        let recorded = sqlx::query!(
            r#"
            INSERT INTO agent_mailbox_messages (
                provider_mailbox_id, message_id, user_id, direction, thread_id,
                from_address, to_addresses, cc_addresses, subject, preview, text_body, at,
                injection_risk, disposition, event_id, traceparent, expected_from_domain
            )
            VALUES ($1, $2, $3, 'inbound', $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
            ON CONFLICT (provider_mailbox_id, message_id) DO UPDATE
            SET injection_risk = EXCLUDED.injection_risk,
                disposition = EXCLUDED.disposition,
                expected_from_domain = EXCLUDED.expected_from_domain,
                event_id = EXCLUDED.event_id,
                traceparent = EXCLUDED.traceparent,
                retry_after = now()
            WHERE agent_mailbox_messages.disposition IS NULL
              AND agent_mailbox_messages.direction = 'inbound'
            "#,
            mail.mailbox.0,
            mail.message.0,
            mail.agent.as_ref(),
            message.thread_id,
            message.from,
            &message.to,
            &message.cc,
            message.subject,
            message.preview,
            message.text_body,
            mail.received_at,
            risk_name(mail.injection_risk),
            mail.disposition.as_ref(),
            Uuid::now_v7(),
            mail.traceparent,
            mail.expected_from_domain.as_ref().map(ExpectedDomain::as_str),
        )
        .execute(&mut *transaction)
        .await?;
        if recorded.rows_affected() != 1 {
            return Ok(false);
        }
        transaction.commit().await?;
        Ok(true)
    }

    /// Claims by pushing `retry_after` past the lease in the same statement,
    /// so a replica that claims next skips these until the lease runs out.
    /// Not traced: it runs every two seconds on every replica, and each
    /// message it claims is relayed in a span of its own.
    async fn claim_due(
        &self,
        limit: u16,
        lease: chrono::Duration,
    ) -> Result<Vec<UnpublishedMail>, Self::Err> {
        let lease_seconds = lease.num_milliseconds() as f64 / 1000.0;
        let rows = sqlx::query_as!(
            ReceivedRow,
            r#"
            UPDATE agent_mailbox_messages AS mail
            SET retry_after = now() + make_interval(secs => $2)
            FROM (
                SELECT provider_mailbox_id, message_id
                FROM agent_mailbox_messages
                WHERE relayed_at IS NULL AND disposition IN ('wake', 'high_risk')
                  AND retry_after <= now()
                ORDER BY retry_after
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            ) AS due
            WHERE mail.provider_mailbox_id = due.provider_mailbox_id
              AND mail.message_id = due.message_id
            RETURNING mail.provider_mailbox_id, mail.message_id, mail.user_id,
                mail.event_id AS "event_id!",
                mail.at AS received_at, mail.injection_risk, mail.disposition AS "disposition!",
                mail.expected_from_domain, mail.traceparent
            "#,
            i64::from(limit),
            lease_seconds,
        )
        .fetch_all(&self.repository.pool)
        .await?;
        rows.into_iter().map(UnpublishedMail::try_from).collect()
    }

    /// Marks it done: `relayed_at` is what the claim skips.
    #[tracing::instrument(skip_all, err)]
    async fn mark_published(&self, unpublished: &UnpublishedMail) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE agent_mailbox_messages
            SET published_at = COALESCE(published_at, now()), relayed_at = now()
            WHERE provider_mailbox_id = $1 AND message_id = $2
            "#,
            unpublished.mail.mailbox.0,
            unpublished.mail.message.0,
        )
        .execute(&self.repository.pool)
        .await?;
        Ok(())
    }

    /// Doubles the wait after each failure, from two seconds to an hour.
    #[tracing::instrument(skip_all, err)]
    async fn defer(&self, unpublished: &UnpublishedMail) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE agent_mailbox_messages
            SET attempts = attempts + 1,
                retry_after = now() + make_interval(secs => LEAST($3, power(2, LEAST(attempts + 1, 12))))
            WHERE provider_mailbox_id = $1 AND message_id = $2 AND relayed_at IS NULL
            "#,
            unpublished.mail.mailbox.0,
            unpublished.mail.message.0,
            MAX_RETRY_DELAY_SECONDS,
        )
        .execute(&self.repository.pool)
        .await?;
        Ok(())
    }
}
