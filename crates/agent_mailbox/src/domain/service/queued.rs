//! Queued sends: mail past a send cap waits in the mailbox index, and the
//! relay sends it once both caps fit, under the provider key it was queued
//! with, so the provider never sends it twice.

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;

use super::{AgentMailboxService, MAX_QUEUED_SENDS, SEND_LIMITS, internal};
use crate::domain::models::{
    AgentMailboxError, CancelQueued, DueSend, ProviderMessageId, QueuedMessage, SendCaps,
    SendFailure, SendReservation,
};
use crate::domain::ports::{
    AgentDirectory, AgentMailboxRepository, MailChanges, MailProvider, ProviderError,
    TeammatesRollout,
};

/// How many queued sends one relay round takes.
pub const SEND_BATCH: u16 = 10;
/// How long a claimed send is held from other replicas: a whole round at its
/// slowest, so no other replica sends one still being sent.
pub const SEND_LEASE: Duration = Duration::minutes(5);
/// The longest a send the provider could not take waits before its next try.
const MAX_RETRY_DELAY: Duration = Duration::hours(1);

/// What one queued send came to, as its span records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum QueuedSendOutcome {
    /// The provider accepted it.
    Sent,
    /// A cap is still full; put off until it fits.
    Limited,
    /// The provider could not take it now; retried later.
    Retried,
    /// Refused for good.
    Failed,
    /// Macro failed; retried once the lease runs out.
    Errored,
}

/// The wait before the next try after `attempts` failed ones: `2^attempts`
/// seconds, at most an hour.
fn retry_delay(attempts: u32) -> Duration {
    let seconds = 2_i64
        .checked_pow(attempts)
        .unwrap_or(i64::MAX)
        .min(MAX_RETRY_DELAY.num_seconds());
    Duration::seconds(seconds)
}

impl<Repository, Provider, Directory, Rollout, Changes>
    AgentMailboxService<Repository, Provider, Directory, Rollout, Changes>
where
    Repository: AgentMailboxRepository,
    Provider: MailProvider,
    Directory: AgentDirectory,
    Rollout: TeammatesRollout,
    Changes: MailChanges,
{
    /// One relay round: send the queued sends that are due. Each is sent in
    /// its own span; a round with nothing due records no span of its own.
    /// Returns how many went out.
    pub async fn send_due(&self) -> Result<usize, AgentMailboxError> {
        let claimed = self
            .repository
            .claim_due_sends(SEND_BATCH, SEND_LEASE)
            .await
            .map_err(internal)?;

        // Each claimed send is `sending` now: one hint per agent.
        let mut claimed_by_agent: HashMap<&MacroUserIdStr<'static>, Vec<ProviderMessageId>> =
            HashMap::new();
        for due in &claimed {
            claimed_by_agent
                .entry(&due.agent)
                .or_default()
                .push(due.id.clone());
        }
        for (agent, ids) in &claimed_by_agent {
            self.changes.changed(agent, ids);
        }

        let mut sent = 0;
        for due in &claimed {
            if self.send_queued(due).await == QueuedSendOutcome::Sent {
                sent += 1;
            }
        }
        Ok(sent)
    }

    async fn send_queued(&self, due: &DueSend) -> QueuedSendOutcome {
        let span = tracing::info_span!(
            "agent_mailbox.queued_send",
            provider.message_id = %due.id.0,
            attempts = due.attempts,
            outcome = tracing::field::Empty,
        );
        async {
            let outcome = self.try_send_queued(due).await.unwrap_or_else(|error| {
                tracing::warn!(error = %error, "queued send failed; retrying after its lease");
                QueuedSendOutcome::Errored
            });
            tracing::Span::current().record("outcome", outcome.as_ref());
            outcome
        }
        .instrument(span)
        .await
    }

    /// Count the send again under its key (a retry counts once), then send
    /// it. Still limited, it waits until both caps fit; a provider that could
    /// not take it tries again later, longer after each failure; one that
    /// refused it, or a reply whose message is gone, fails it for good.
    async fn try_send_queued(&self, due: &DueSend) -> Result<QueuedSendOutcome, AgentMailboxError> {
        // Mail goes out only for a seated agent whose teammates are on, as a
        // send made now would.
        let seated = self
            .directory
            .agent_name(&due.agent)
            .await
            .map_err(internal)?
            .is_some();
        if !seated || !self.rollout.enabled(&due.agent).await {
            return self.fail(due, SendFailure::NotAnAgent).await;
        }

        let now = Utc::now();
        let reservation = self
            .repository
            .reserve_send(&due.agent, due.send_key, SEND_LIMITS, now)
            .await
            .map_err(internal)?;
        match reservation {
            SendReservation::Proceed => {}
            SendReservation::LimitReached { retry_at } => {
                return self.put_off(due, retry_at, due.attempts).await;
            }
            SendReservation::KeyExpired => return self.fail(due, SendFailure::KeyExpired).await,
        }

        let sent = match &due.message {
            QueuedMessage::New(message) => {
                self.provider
                    .send(&due.mailbox, message, due.send_key)
                    .await
            }
            QueuedMessage::Reply { message, reply } => {
                self.provider
                    .reply(&due.mailbox, message, reply, due.send_key)
                    .await
            }
        };
        match sent {
            Ok(sent) => {
                let recorded = self
                    .repository
                    .mark_queued_sent(due, &sent, Utc::now())
                    .await
                    .map_err(internal)?;
                if recorded {
                    // The queued entry is gone; the sent one takes its place.
                    self.changes
                        .changed(&due.agent, &[due.id.clone(), sent.id.clone()]);
                } else {
                    // Another relay took it after this one's lease ran out
                    // and recorded it; the provider sent the key once.
                    tracing::warn!("a queued send was recorded by another relay");
                }
                Ok(QueuedSendOutcome::Sent)
            }
            Err(ProviderError::SendLimit) => {
                let send_at = self.provider_retry_at(&due.agent).await?;
                self.put_off(due, send_at, due.attempts).await
            }
            Err(
                ProviderError::Rejected | ProviderError::AddressTaken | ProviderError::MailboxLimit,
            ) => self.fail(due, SendFailure::Rejected).await,
            Err(ProviderError::NotFound) => self.fail(due, SendFailure::NotFound).await,
            Err(error @ (ProviderError::Unavailable | ProviderError::KeyRefused)) => {
                tracing::warn!(error = %error, "the provider could not take a queued send");
                let attempts = due.attempts.saturating_add(1);
                self.repository
                    .reschedule_queued(due, now + retry_delay(attempts), attempts)
                    .await
                    .map_err(internal)?;
                self.changes
                    .changed(&due.agent, std::slice::from_ref(&due.id));
                Ok(QueuedSendOutcome::Retried)
            }
        }
    }

    async fn put_off(
        &self,
        due: &DueSend,
        send_at: DateTime<Utc>,
        attempts: u32,
    ) -> Result<QueuedSendOutcome, AgentMailboxError> {
        self.repository
            .reschedule_queued(due, send_at, attempts)
            .await
            .map_err(internal)?;
        self.changes
            .changed(&due.agent, std::slice::from_ref(&due.id));
        Ok(QueuedSendOutcome::Limited)
    }

    async fn fail(
        &self,
        due: &DueSend,
        failure: SendFailure,
    ) -> Result<QueuedSendOutcome, AgentMailboxError> {
        tracing::warn!(failure = failure.as_ref(), "a queued send failed for good");
        self.repository
            .fail_queued(due, failure)
            .await
            .map_err(internal)?;
        self.changes
            .changed(&due.agent, std::slice::from_ref(&due.id));
        Ok(QueuedSendOutcome::Failed)
    }

    /// Cancel one of the agent's queued sends. `SendInProgress` while the
    /// relay is sending it (it goes out); `NotFound` when it is not queued:
    /// already sent, failed, or never there.
    #[tracing::instrument(skip_all, err)]
    pub async fn cancel_queued(
        &self,
        agent: &MacroUserIdStr<'_>,
        queued: &ProviderMessageId,
    ) -> Result<(), AgentMailboxError> {
        self.ensure(agent).await?;
        let cancelled = self
            .repository
            .cancel_queued(agent, queued)
            .await
            .map_err(internal)?;
        match cancelled {
            CancelQueued::Cancelled => {
                self.changes.changed(agent, std::slice::from_ref(queued));
                Ok(())
            }
            CancelQueued::InProgress => Err(AgentMailboxError::SendInProgress),
            CancelQueued::NotQueued => Err(AgentMailboxError::NotFound),
        }
    }

    /// The mailbox's send caps as they stand, and its queue.
    #[tracing::instrument(skip_all, err)]
    pub async fn send_caps(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<SendCaps, AgentMailboxError> {
        self.ensure(agent).await?;
        self.repository
            .send_caps(agent, SEND_LIMITS, MAX_QUEUED_SENDS, Utc::now())
            .await
            .map_err(internal)
    }
}
