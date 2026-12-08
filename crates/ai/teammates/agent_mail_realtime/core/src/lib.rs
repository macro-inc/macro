#![deny(missing_docs)]
//! Part of `agent_mail_realtime`: the fan-out service and the port it reads hints from.
//!
//! Live fan-out of `macro.agent_mail` hints to subscribers on this process,
//! keyed by agent. Hints carry message ids only and grant nothing: the
//! GraphQL subscription re-reads each id as its subscriber through
//! `team_agents`' oversight. No composition root; starts no tasks itself.

#[cfg(test)]
mod test;

use std::{future::Future, num::NonZeroUsize, time::Duration};

use agent_mail_events::AgentMailTopicEvent;
use broadcast::{BroadcastManager, BroadcastSubscription, GlobalSpawner};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::prelude::{Report, ResultExt as _};
use tokio_retry::{Retry, strategy::ExponentialBackoff};

/// Hints retained per agent channel for subscribers that fall behind.
const BROADCAST_BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(64).unwrap();
/// Hints a subscriber may hold before it is closed as slow; it then re-reads
/// the mailbox. A walk publishes one hint per page of 50 messages, so this
/// covers a whole walk (20 pages) and a relay round many times over.
const SUBSCRIBER_BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(256).unwrap();
/// Consecutive failed receives before `run` returns for its supervisor.
const MAX_RECEIVE_ATTEMPTS: usize = 5;

fn receive_retry_strategy() -> impl Iterator<Item = Duration> {
    ExponentialBackoff::from_millis(2)
        .factor(500)
        .take(MAX_RECEIVE_ATTEMPTS - 1)
}

/// One hint: messages of an agent's mailbox index that were created,
/// changed or removed, and the trace of the write that published it, so a
/// delivery can link back to it across the Kafka hop.
#[derive(Clone, Debug, PartialEq)]
pub struct MailHint {
    /// The agent whose mailbox changed.
    pub agent: MacroUserIdStr<'static>,
    /// The messages, as the mailbox names them.
    pub message_ids: Vec<String>,
    /// The publishing span, when the record carried a valid trace context.
    pub origin: Option<opentelemetry::trace::SpanContext>,
}

impl MailHint {
    /// The hint an event gives: `mail.changed` names the changed messages,
    /// `mail.received` the message it recorded.
    #[must_use]
    pub fn from_event(
        event: &AgentMailTopicEvent,
        origin: Option<opentelemetry::trace::SpanContext>,
    ) -> Self {
        Self {
            agent: event.recipient_user_id().clone(),
            message_ids: event.message_ids(),
            origin,
        }
    }
}

/// The source of mail hints published after this process started.
pub trait MailHintConsumer: Send + Sync {
    /// The next hint. Cancel-safe.
    fn recv(&self) -> impl Future<Output = Result<MailHint, Report>> + Send;
}

/// Subscriptions to one agent's mail hints. Object-safe
/// (`Arc<dyn MailHints>`) so GraphQL request data holds it without the
/// consumer's type.
pub trait MailHints: Send + Sync {
    /// Hints for `agent`'s mailbox from now on. The subscription closes with
    /// a reason when it falls behind; the reader then re-reads the mailbox.
    fn subscribe(&self, agent: MacroUserIdStr<'static>) -> BroadcastSubscription<MailHint>;
}

/// Distributes consumed hints to this process's subscribers. It holds no
/// consumer, so it exists (and subscriptions open) even while the consumer
/// cannot be built yet; `run` takes the consumer.
pub struct AgentMailRealtime {
    broadcasts: BroadcastManager<GlobalSpawner, MacroUserIdStr<'static>, MailHint>,
}

impl Default for AgentMailRealtime {
    fn default() -> Self {
        Self {
            broadcasts: BroadcastManager::new(GlobalSpawner, BROADCAST_BUFFER_CAPACITY),
        }
    }
}

impl AgentMailRealtime {
    /// Receive and distribute hints from `consumer` until receiving fails
    /// five times in a row; run it in a supervised task that restarts it.
    pub async fn run(&self, consumer: &impl MailHintConsumer) -> Result<(), Report> {
        loop {
            let hint = Retry::start(receive_retry_strategy(), || consumer.recv())
                .await
                .context(format!(
                    "failed to receive an agent mail hint after {MAX_RECEIVE_ATTEMPTS} attempts"
                ))?;
            let span = tracing::info_span!(
                "agent_mail.hint.distribute",
                agent_id = %agent_credentials::telemetry_id(hint.agent.as_ref()),
                hint_ids = hint.message_ids.len(),
                delivered = tracing::field::Empty,
            );
            let delivered = span.in_scope(|| self.distribute(hint));
            span.record("delivered", delivered);
        }
    }

    /// Hand one hint to its agent's subscribers here; how many there were.
    /// A hint for a mailbox nobody here watches is dropped.
    pub fn distribute(&self, hint: MailHint) -> usize {
        let agent = hint.agent.clone();
        self.broadcasts.publish(&agent, hint).unwrap_or(0)
    }
}

impl MailHints for AgentMailRealtime {
    fn subscribe(&self, agent: MacroUserIdStr<'static>) -> BroadcastSubscription<MailHint> {
        self.broadcasts.subscribe(agent, SUBSCRIBER_BUFFER_CAPACITY)
    }
}
