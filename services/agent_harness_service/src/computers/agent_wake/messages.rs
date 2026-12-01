//! Wakes agent teammates for posted messages, from the `macro.messages`
//! topic: a hibernated teammate's chat stream is closed, so nothing reaches
//! it until its computer runs again.
//!
//! A teammate is woken for a message it is mentioned in (any parent), and in
//! a channel it is in, for a direct message or a reply in a thread it posted
//! in; never for its own message. Offsets are committed once a message's
//! wakes have started; the wakes run beside the consumer, bounded and with a
//! deadline, and are retried a few times. A lookup that keeps failing is
//! logged and skipped.

use std::sync::Arc;
use std::time::Duration;

use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer, consumer_span, record_span_error};
use macro_event_broker::{
    KafkaConsumerAdapter, MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_user_id::user_id::MacroUserIdStr;
use messages::domain::events::MessagePostedMetadata;
use messages::domain::models::MessageParent;
use messages::outbound::broker::{MessageMacroEvent, MessageTopicEvent};
use rdkafka::consumer::CommitMode;
use rdkafka::message::BorrowedMessage;
use sqlx::PgPool;
use tokio_retry::{Retry, strategy::ExponentialBackoff};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use uuid::Uuid;

use super::{AgentWaker, CoalescedWaker, WakeCause};

#[cfg(test)]
mod test;

/// Consumer group owning the message offsets of teammate wakes.
struct AgentWakeConsumerGroup;

impl GroupName for AgentWakeConsumerGroup {
    const GROUP_NAME: &'static str = "agent-teammate-wake";
    // A message from before this consumer existed is old news.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

macro_event_broker::declare_topics!(DeclaredMacroEvent: MessageMacroEvent);

type WakeKafkaAdapter = KafkaConsumerAdapter<AgentWakeConsumerGroup, DeclaredMacroEvent>;
type WakeConsumer = MacroEventConsumerService<DeclaredMacroEvent, WakeKafkaAdapter>;

const LOOKUP_ATTEMPTS: usize = 3;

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
                .filter(|mention| mention.entity_type == "user")
                .map(|mention| mention.entity_id.clone())
                .collect(),
        }
    }
}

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
                let agent = MacroUserIdStr::try_from(row.user_id).ok()?;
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
                        attempts = WAKE_ATTEMPTS,
                        "gave up waking an agent teammate for a message"
                    ),
                    Err(_) => tracing::error!("waking an agent teammate for a message timed out"),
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

/// Start waking the teammates `posted` is for.
pub async fn wake_for_message<Waker: AgentWaker>(
    audience: &impl TeammateAudience,
    wakes: &MessageWakes<Waker>,
    posted: &PostedMessage,
) {
    if posted.channel.is_none() && posted.mentioned.is_empty() {
        return;
    }
    let retries = ExponentialBackoff::from_millis(2)
        .factor(100)
        .max_delay(Duration::from_secs(5))
        .take(LOOKUP_ATTEMPTS - 1);
    let teammates = match Retry::start(retries, || audience.teammates_to_wake(posted)).await {
        Ok(teammates) => teammates,
        Err(error) => {
            tracing::error!(
                error = ?error,
                attempts = LOOKUP_ATTEMPTS,
                "skipping teammate wakes for a message after lookup retries"
            );
            return;
        }
    };
    tracing::Span::current().record("teammates", teammates.len());
    for (agent, cause) in teammates {
        wakes.start(agent, cause).await;
    }
}

/// Consume posted messages until `shutdown`, waking the teammates they are for.
pub async fn run<Waker: AgentWaker>(
    brokers: &str,
    audience: impl TeammateAudience,
    waker: Arc<CoalescedWaker<Waker>>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let consumer = KafkaEventConsumer::<AgentWakeConsumerGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<AgentWakeConsumerGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()
        .map_err(|error| anyhow::anyhow!("failed to subscribe to message events: {error:?}"))?;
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
                        tracing::error!(error = ?error, "failed to receive message event");
                        continue;
                    }
                };
                let kafka_message = message.inner();
                let span = consumer_span(kafka_message, AgentWakeConsumerGroup::GROUP_NAME);
                async {
                    match message.decode_payload() {
                        Ok(DeclaredMacroEvent::MessageMacroEvent(event)) => {
                            tracing::Span::current()
                                .record("macro.event.id", tracing::field::display(event.event().event_id));
                            if let MessageTopicEvent::Posted(posted) = &event.event().event {
                                let posted = PostedMessage::from(posted);
                                wake_for_message(&audience, &wakes, &posted)
                                    .instrument(tracing::info_span!("computer.wake_for_message", teammates = tracing::field::Empty))
                                    .await;
                            }
                        }
                        Err(error) => {
                            record_span_error(&tracing::Span::current(), &error);
                            tracing::error!(error = ?error, "dropping undecodable message event");
                        }
                    }
                    commit(&consumer, kafka_message);
                }
                .instrument(span)
                .await;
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
