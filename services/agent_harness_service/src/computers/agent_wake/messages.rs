//! Wakes agent teammates for events from `macro.messages`, `macro.passwords`,
//! and `macro.agent_approvals`: a hibernated teammate's event streams are
//! closed, so nothing reaches it until its computer runs again.
//!
//! A teammate is woken for:
//! - a message it is mentioned in (any parent), and in a channel it is in,
//!   for a direct message or a reply in a thread it posted in; never for its
//!   own message (`macro.messages`),
//! - an answer to its credential request card or a resolution of its vault
//!   access request (`macro.passwords`),
//! - an answer to its approval request card (`macro.agent_approvals`).
//!
//! Offsets are committed once an event's wakes have started; the wakes run
//! beside the consumer, bounded and with a deadline, and are retried a few
//! times. A message audience lookup that fails is tried again, with backoff,
//! until it succeeds or the consumer shuts down; the offset is never committed
//! past a message whose teammates were not looked up, so a restart reads it
//! again.

use std::sync::Arc;
use std::time::Duration;

use agent_approval_events::{AgentApprovalMacroEvent as Approval, AgentApprovalTopicEvent};
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer, consumer_span, record_span_error};
use macro_event_broker_core::{
    MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use macro_user_id::user_id::MacroUserIdStr;
use messages_core::events::{
    MessageMacroEvent as Message, MessagePostedMetadata, MessageTopicEvent,
};
use messages_core::models::MessageParent;
use password_events::{PasswordMacroEvent as Password, PasswordTopicEvent};
use rdkafka::consumer::CommitMode;
use rdkafka::message::BorrowedMessage;
use tokio_retry::{Retry, strategy::ExponentialBackoff};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use uuid::Uuid;

use super::{AgentWaker, CoalescedWaker, WakeCause};

mod pg;
#[cfg(test)]
mod test;

pub use pg::PgTeammateAudience;

/// Consumer group owning the message, password, and approval offsets of
/// teammate wakes.
struct AgentWakeConsumerGroup;

impl GroupName for AgentWakeConsumerGroup {
    const GROUP_NAME: &'static str = "agent-teammate-wake";
    // Events from before this consumer subscribed to a topic are old news.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

macro_event_broker_core::declare_topics!(DeclaredMacroEvent: Message, Password, Approval);

type WakeKafkaAdapter = KafkaConsumerAdapter<AgentWakeConsumerGroup, DeclaredMacroEvent>;
type WakeConsumer = MacroEventConsumerService<DeclaredMacroEvent, WakeKafkaAdapter>;

/// The longest wait between two tries of a failed audience lookup.
const LOOKUP_MAX_DELAY: Duration = Duration::from_secs(5);

/// Which agent teammates a posted message is for.
pub trait TeammateAudience: Send + Sync + 'static {
    /// The agent teammates among `mentioned` (in whichever parent), and, in
    /// `channel`, its agent teammate members when it is a direct message, or
    /// who posted in `thread`; never `sender`.
    fn teammates_to_wake(
        &self,
        message: &PostedMessage,
    ) -> impl Future<Output = anyhow::Result<Vec<(MacroUserIdStr<'static>, WakeCause)>>> + Send;
}

/// The `entity_type` of a mention of a user: the messages crate keeps it as
/// a string.
const USER_MENTION: &str = "user";

/// What the audience lookup needs of a posted message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostedMessage {
    /// The channel, when the message is in one.
    pub channel: Option<Uuid>,
    /// The thread root of a reply.
    pub thread: Option<Uuid>,
    /// The author's id (a user or a bot principal).
    pub sender: String,
    /// The users the message mentions.
    pub mentioned: Vec<String>,
}

impl From<&MessagePostedMetadata> for PostedMessage {
    fn from(posted: &MessagePostedMetadata) -> Self {
        Self {
            channel: match posted.parent {
                MessageParent::Channel(channel) => Some(channel),
                _ => None,
            },
            thread: posted.thread_id,
            sender: posted.sender.as_ref().to_owned(),
            mentioned: posted
                .mentions
                .iter()
                .filter(|mention| mention.entity_type == USER_MENTION)
                .map(|mention| mention.entity_id.clone())
                .collect(),
        }
    }
}

/// Wakes running at once for messages; past it the consumer waits for a
/// slot, so a burst of restores slows reading instead of piling up.
const WAKE_SLOTS: usize = 16;
/// How long one wake (its retries included) may take before it is given up;
/// the overcommit pass still retries a wake it asked for.
const WAKE_TIMEOUT: Duration = Duration::from_secs(60);
const WAKE_ATTEMPTS: usize = 3;

/// The wakes started for messages: bounded, each with a deadline, and run
/// beside the consumer so a slow restore never holds up the next message.
pub struct MessageWakes<Waker> {
    waker: Arc<CoalescedWaker<Waker>>,
    slots: Arc<tokio::sync::Semaphore>,
    tasks: tokio_util::task::TaskTracker,
}

impl<Waker: AgentWaker> MessageWakes<Waker> {
    /// Wakes through `waker`, [`WAKE_SLOTS`] at a time.
    pub fn new(waker: Arc<CoalescedWaker<Waker>>) -> Self {
        Self {
            waker,
            slots: Arc::new(tokio::sync::Semaphore::new(WAKE_SLOTS)),
            tasks: tokio_util::task::TaskTracker::new(),
        }
    }

    /// Start waking `agent` once a slot is free; returns when it started.
    async fn start(&self, agent: MacroUserIdStr<'static>, cause: WakeCause) {
        let Ok(slot) = Arc::clone(&self.slots).acquire_owned().await else {
            return;
        };
        let waker = Arc::clone(&self.waker);
        self.tasks.spawn(
            async move {
                let _slot = slot;
                let retries = ExponentialBackoff::from_millis(2)
                    .factor(250)
                    .max_delay(Duration::from_secs(5))
                    .take(WAKE_ATTEMPTS - 1);
                let woke = tokio::time::timeout(
                    WAKE_TIMEOUT,
                    Retry::start(retries, || waker.wake(&agent, cause)),
                )
                .await;
                match woke {
                    Ok(Ok(_)) => {}
                    Ok(Err(error)) => tracing::error!(
                        error = ?error,
                        cause = <&'static str>::from(cause),
                        attempts = WAKE_ATTEMPTS,
                        "gave up waking an agent teammate for an event"
                    ),
                    Err(_) => tracing::error!(
                        cause = <&'static str>::from(cause),
                        "waking an agent teammate for an event timed out"
                    ),
                }
            }
            .instrument(tracing::Span::current()),
        );
    }

    /// Wait until every wake started so far finished.
    #[cfg(test)]
    pub async fn settled(&self) {
        self.tasks.close();
        self.tasks.wait().await;
        self.tasks.reopen();
    }
}

/// How handing a message on ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum MessageWake {
    /// The wakes of every teammate it is for started (maybe none): commit it.
    Started,
    /// Shutdown came while its teammates could not be looked up: leave it
    /// uncommitted, so it is read again.
    ShutDown,
}

/// Start waking the teammates `posted` is for. A failed lookup is tried
/// again, with backoff, until it succeeds or `shutdown`.
pub async fn wake_for_message<Waker: AgentWaker>(
    audience: &impl TeammateAudience,
    wakes: &MessageWakes<Waker>,
    posted: &PostedMessage,
    shutdown: &CancellationToken,
) -> MessageWake {
    let span = tracing::Span::current();
    if posted.channel.is_none() && posted.mentioned.is_empty() {
        span.record("outcome", <&str>::from(MessageWake::Started));
        return MessageWake::Started;
    }
    let mut delays = ExponentialBackoff::from_millis(2)
        .factor(100)
        .max_delay(LOOKUP_MAX_DELAY);
    let mut attempts: u32 = 0;
    let teammates = loop {
        attempts += 1;
        match audience.teammates_to_wake(posted).await {
            Ok(teammates) => break teammates,
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    attempts,
                    "looking up the teammates a message is for failed; trying again"
                );
                let delay = delays.next().unwrap_or(LOOKUP_MAX_DELAY);
                tokio::select! {
                    () = shutdown.cancelled() => {
                        span.record("lookup_attempts", attempts);
                        span.record("outcome", <&str>::from(MessageWake::ShutDown));
                        return MessageWake::ShutDown;
                    }
                    () = tokio::time::sleep(delay) => {}
                }
            }
        }
    };
    span.record("lookup_attempts", attempts);
    span.record("teammates", teammates.len());
    for (agent, cause) in teammates {
        wakes.start(agent, cause).await;
    }
    span.record("outcome", <&str>::from(MessageWake::Started));
    MessageWake::Started
}

/// The direct teammate wake an event from `macro.passwords` or
/// `macro.agent_approvals` asks for, if any.
pub(crate) fn direct_wake(
    event: &DeclaredMacroEvent,
) -> Option<(MacroUserIdStr<'static>, WakeCause)> {
    match event {
        DeclaredMacroEvent::Password(event) => match &event.event().event {
            PasswordTopicEvent::CredentialRequestAnswered(metadata) => Some((
                metadata.recipient_user_id.clone(),
                WakeCause::CredentialRequestAnswered,
            )),
            PasswordTopicEvent::AccessRequestResolved(metadata) => Some((
                metadata.recipient_user_id.clone(),
                WakeCause::PasswordAccessResolved,
            )),
            PasswordTopicEvent::CredentialChanged(_)
            | PasswordTopicEvent::CredentialRequested(_) => None,
        },
        DeclaredMacroEvent::Approval(event) => match &event.event().event {
            AgentApprovalTopicEvent::Answered(metadata) => Some((
                metadata.recipient_user_id.clone(),
                WakeCause::ApprovalAnswered,
            )),
            AgentApprovalTopicEvent::Requested(_) => None,
        },
        DeclaredMacroEvent::Message(_) => None,
    }
}

/// Start waking the teammates `event` concerns. Returns [`MessageWake::ShutDown`]
/// only when `shutdown` cancels a retrying message audience lookup, so the
/// caller leaves that record uncommitted.
pub async fn wake_for_event<Waker: AgentWaker>(
    audience: &impl TeammateAudience,
    wakes: &MessageWakes<Waker>,
    event: &DeclaredMacroEvent,
    shutdown: &CancellationToken,
) -> MessageWake {
    match event {
        DeclaredMacroEvent::Message(message_event) => {
            tracing::Span::current().record(
                "macro.event.id",
                tracing::field::display(message_event.event().event_id),
            );
            if let MessageTopicEvent::Posted(posted) = &message_event.event().event {
                let posted = PostedMessage::from(posted);
                return wake_for_message(audience, wakes, &posted, shutdown)
                    .instrument(tracing::info_span!(
                        "computer.wake_for_message",
                        teammates = tracing::field::Empty,
                        lookup_attempts = tracing::field::Empty,
                        outcome = tracing::field::Empty,
                    ))
                    .await;
            }
            MessageWake::Started
        }
        DeclaredMacroEvent::Password(password_event) => {
            tracing::Span::current().record(
                "macro.event.id",
                tracing::field::display(password_event.event().event_id),
            );
            if let Some((agent, cause)) = direct_wake(event) {
                wakes.start(agent, cause).await;
            }
            MessageWake::Started
        }
        DeclaredMacroEvent::Approval(approval_event) => {
            tracing::Span::current().record(
                "macro.event.id",
                tracing::field::display(approval_event.event().event_id),
            );
            if let Some((agent, cause)) = direct_wake(event) {
                wakes.start(agent, cause).await;
            }
            MessageWake::Started
        }
    }
}

/// Consume message, password, and approval events until `shutdown`, waking the
/// teammates they are for.
pub async fn run<Waker: AgentWaker>(
    brokers: &str,
    audience: impl TeammateAudience,
    waker: Arc<CoalescedWaker<Waker>>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let consumer = KafkaEventConsumer::<AgentWakeConsumerGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<AgentWakeConsumerGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()
        .map_err(|error| anyhow::anyhow!("failed to subscribe to agent wake events: {error:?}"))?;
    let consumer = WakeConsumer::new(consumer);
    let wakes = MessageWakes::new(waker);
    tracing::info!(
        topics = ?DeclaredMacroEvent::topics(),
        group = AgentWakeConsumerGroup::GROUP_NAME,
        "agent teammate wake consumer listening"
    );
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return Ok(()),
            result = consumer.recv() => {
                let message = match result {
                    Ok(message) => message,
                    Err(error) => {
                        tracing::error!(error = ?error, "failed to receive agent wake event");
                        continue;
                    }
                };
                let kafka_message = &**message.inner();
                let span = consumer_span(kafka_message, AgentWakeConsumerGroup::GROUP_NAME);
                let woke = async {
                    match message.decode_payload() {
                        Ok(event) => {
                            let woke = wake_for_event(&audience, &wakes, &event, &shutdown).await;
                            if woke == MessageWake::ShutDown {
                                return woke;
                            }
                        }
                        Err(error) => {
                            record_span_error(&tracing::Span::current(), &error);
                            tracing::error!(error = ?error, "dropping undecodable agent wake event");
                        }
                    }
                    commit(&consumer, kafka_message);
                    MessageWake::Started
                }
                .instrument(span)
                .await;
                if woke == MessageWake::ShutDown {
                    return Ok(());
                }
            }
        }
    }
}

fn commit(consumer: &WakeConsumer, message: &BorrowedMessage<'_>) {
    consumer
        .inner()
        .commit_message(message, CommitMode::Async)
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "failed to commit teammate wake offset");
        })
        .ok();
}
