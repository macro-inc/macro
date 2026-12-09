//! Kafka consumer that feeds broker events into webhook ingestion.
//!
//! Subscribes to every public topic ([`DeclaredMacroEvent`]) and hands every
//! decoded event envelope to a [`WebhookEventIngestionService`]. A record of a
//! topic ingested only as plain public events (not one of
//! [`FAMILY_INGESTED_TOPICS`]) is skipped before decoding while no webhook
//! names any of that topic's events
//! ([`WebhookEventIngestionService::wants_public_topic`]): most of the email
//! family's traffic, for example, matches no webhook. Skipped offsets are
//! committed in batches, at most every [`SKIPPED_COMMIT_INTERVAL`] or with the
//! next ingested record's commit; a restart before then reads them again and
//! skips them again.
//!
//! Delivery is at-least-once: an event's offset is committed only after the
//! ingestion service accepted it or permanently rejected it. Transient
//! ingestion failures (e.g. the database being briefly unavailable while
//! resolving entity access) are retried in-process with exponential backoff;
//! if a transient failure outlives every attempt the consumer exits with an
//! error *without* committing, so the supervising restart loop redelivers the
//! event and retries durably. Undecodable messages are logged and skipped
//! rather than wedging the partition. The transport mirrors
//! `KafkaEventPublisher`: plaintext for
//! `ENVIRONMENT=local`, TLS + SASL/OAUTHBEARER with MSK IAM otherwise.
//!
//! For local testing, run with `RUST_LOG=webhook=trace` to see every received
//! message, decoded event, ingestion attempt, and offset commit.

#[cfg(test)]
mod test;

use crate::topics::DeclaredMacroEvent;
use anyhow::Context as _;
use event_stream_core::topics::FAMILY_INGESTED_TOPICS;
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer};
use macro_event_broker_core::{
    MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use rdkafka::TopicPartitionList;
use rdkafka::consumer::CommitMode;
use rdkafka::message::{BorrowedMessage, Message};
use std::collections::HashMap;
use std::future::Future;
use std::time::Duration;
use tokio_retry::{RetryIf, strategy::ExponentialBackoff};
use webhook_core::ingestion::{WebhookEventIngestionError, WebhookEventIngestionService};

/// Consumer group for webhook event ingestion. Offsets are committed under
/// this group, so restarts resume where the previous run left off.
struct WebhookEventIngestionConsumerGroup;

impl GroupName for WebhookEventIngestionConsumerGroup {
    const GROUP_NAME: &'static str = "webhook-event-ingestion";
    // Deliberate for every topic that joins this group's subscription (first
    // `macro.messages`, then each family made public since): a topic with no
    // committed offset starts at its head instead of replaying its retention
    // into webhooks. Existing topics resume from their committed offsets.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

type WebhookKafkaAdapter =
    KafkaConsumerAdapter<WebhookEventIngestionConsumerGroup, DeclaredMacroEvent>;
type WebhookKafkaConsumer = MacroEventConsumerService<DeclaredMacroEvent, WebhookKafkaAdapter>;

/// Maximum in-process ingestion attempts per event before the consumer bails
/// out and lets a restart redeliver from the last committed offset.
const MAX_INGEST_ATTEMPTS: u32 = 5;

/// Delay before the first ingestion retry; doubles on each subsequent retry.
/// The worst-case total backoff (1+2+4+8 = 15s) stays well under librdkafka's
/// default `max.poll.interval.ms` (300s), so retrying never evicts this
/// consumer from its group.
const INGEST_RETRY_BASE_DELAY: Duration = Duration::from_secs(1);

fn ingest_retry_strategy() -> impl Iterator<Item = Duration> {
    ExponentialBackoff::from_millis(2)
        .factor(500)
        .take((MAX_INGEST_ATTEMPTS - 1) as usize)
}

/// Longest a skipped record's offset waits to be committed when no ingested
/// record's commit carries it first.
const SKIPPED_COMMIT_INTERVAL: Duration = Duration::from_secs(1);

/// Offsets of skipped records not committed yet: the next offset to read on
/// each partition, by topic and partition.
#[derive(Default)]
struct SkippedOffsets(HashMap<(String, i32), i64>);

impl SkippedOffsets {
    fn skip(&mut self, topic: &str, partition: i32, offset: i64) {
        self.0
            .insert((topic.to_owned(), partition), offset.saturating_add(1));
    }

    /// Forget a partition whose later record is being committed anyway.
    fn covered(&mut self, topic: &str, partition: i32) {
        self.0.remove(&(topic.to_owned(), partition));
    }

    /// The pending offsets as a commit list, emptying the set.
    fn take(&mut self) -> Option<TopicPartitionList> {
        if self.0.is_empty() {
            return None;
        }
        let mut offsets = TopicPartitionList::new();
        for ((topic, partition), next) in self.0.drain() {
            if let Err(error) =
                offsets.add_partition_offset(&topic, partition, rdkafka::Offset::Offset(next))
            {
                tracing::error!(error = ?error, topic, partition, "failed to list a skipped offset");
            }
        }
        Some(offsets)
    }
}

/// Commit the offsets of skipped records, logging a failure.
fn commit_skipped(consumer: &WebhookKafkaConsumer, skipped: &mut SkippedOffsets) {
    let Some(offsets) = skipped.take() else {
        return;
    };
    if let Err(error) = consumer.inner().commit_offsets(&offsets, CommitMode::Async) {
        tracing::error!(error = ?error, "failed to commit skipped offsets");
    }
}

/// Whether a record of `topic` can be skipped before decoding: its topic is
/// ingested only as plain public events and no webhook names one of them. A
/// failed interest check ingests the record as usual.
async fn skippable<S: WebhookEventIngestionService>(service: &S, topic: &str) -> bool {
    if FAMILY_INGESTED_TOPICS.contains(&topic) {
        return false;
    }
    match service.wants_public_topic(topic).await {
        Ok(wanted) => !wanted,
        Err(error) => {
            tracing::warn!(error = ?error, topic, "webhook interest check failed; ingesting");
            false
        }
    }
}

/// Commit `message`'s offset, logging the outcome.
fn commit_logged(consumer: &WebhookKafkaConsumer, message: &BorrowedMessage<'_>) {
    match consumer.inner().commit_message(message, CommitMode::Async) {
        Ok(()) => tracing::trace!(
            partition = message.partition(),
            offset = message.offset(),
            "committed offset"
        ),
        Err(error) => tracing::error!(
            error = ?error,
            partition = message.partition(),
            offset = message.offset(),
            "failed to commit offset"
        ),
    }
}

/// Ingest one decoded event, retrying transient failures with exponential
/// backoff.
///
/// Returns `Ok(())` when the event was ingested or permanently rejected (both
/// safe to commit) and `Err` when a transient failure survived every attempt —
/// the caller must exit without committing so the event is redelivered.
async fn ingest_with_retry<S: WebhookEventIngestionService>(
    service: &S,
    event: &DeclaredMacroEvent,
    partition: i32,
    offset: i64,
) -> anyhow::Result<()> {
    let mut attempt = 0u32;
    let result = RetryIf::start(
        ingest_retry_strategy(),
        || {
            attempt += 1;
            async move {
                tracing::trace!(partition, offset, attempt, "ingesting broker event");
                let result = match event {
                    DeclaredMacroEvent::DocumentMacroEvent(event) => {
                        service.ingest_document_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::ChannelMacroEvent(event) => {
                        service.ingest_channel_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::CallNotificationMacroEvent(event) => {
                        service
                            .ingest_call_notification_event(event.event().clone())
                            .await
                    }
                    DeclaredMacroEvent::MessageMacroEvent(event) => {
                        service.ingest_message_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::WebhookMacroEvent(event) => {
                        service.ingest_webhook_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::AgentSessionMacroEvent(event) => {
                        service
                            .ingest_agent_trigger_event(event.event().clone())
                            .await
                    }
                    DeclaredMacroEvent::AgentSessionLifecycleMacroEvent(event) => {
                        service
                            .ingest_agent_session_lifecycle_event(event.event().clone())
                            .await
                    }
                    DeclaredMacroEvent::PasswordMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::UserMacroEvent(event) => {
                        service.ingest_user_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::ProjectMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::ChatMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::DatabaseMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::FormMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::InitiativeMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::PropertyMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::CallMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::GithubPullRequestMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::EmailMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::CalendarMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::ActivityMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::JsonNotificationMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::MentionMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::TeamMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::BotMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::GithubWebhookMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::AgentMailMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::TimeEntryMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                    DeclaredMacroEvent::AgentApprovalMacroEvent(event) => {
                        service.ingest_public_event(event.event().clone()).await
                    }
                };

                match &result {
                    Ok(()) => {
                        tracing::trace!(partition, offset, attempt, "broker event ingested")
                    }
                    Err(error) if error.is_transient() && attempt < MAX_INGEST_ATTEMPTS => {
                        let delay = INGEST_RETRY_BASE_DELAY * 2u32.pow(attempt - 1);
                        tracing::warn!(
                            error = ?error,
                            partition,
                            offset,
                            attempt,
                            delay_secs = delay.as_secs_f32(),
                            "transient ingestion failure, retrying"
                        );
                    }
                    Err(_) => {}
                }
                result
            }
        },
        |error: &WebhookEventIngestionError| error.is_transient(),
    )
    .await;

    match result {
        Ok(()) => Ok(()),
        Err(error) if !error.is_transient() => {
            tracing::error!(
                error = ?error,
                partition,
                offset,
                "dropping broker event after non-retryable ingestion failure"
            );
            Ok(())
        }
        Err(error) => Err(error).with_context(|| {
            format!(
                "transient ingestion failure persisted after \
                 {MAX_INGEST_ATTEMPTS} attempts \
                 (partition {partition} offset {offset})"
            )
        }),
    }
}

/// Run the webhook event consumer until `shutdown` resolves.
///
/// Connects to `brokers` and subscribes to the topics of
/// [`DeclaredMacroEvent`] under the `webhook-event-ingestion` consumer group. Every decoded event is fed to
/// `service`, committing each offset only
/// after ingestion succeeds (see `ingest_with_retry` for the retry policy).
/// Returns an error when the consumer cannot be created or subscribed, or when
/// a transient ingestion failure exhausts its in-process retries; callers
/// should treat that as fatal and restart, which redelivers the uncommitted
/// event. Pass `std::future::pending()` as `shutdown` to run until the process
/// exits.
pub async fn run_webhook_event_consumer<S>(
    brokers: &str,
    service: S,
    shutdown: impl Future<Output = ()> + Send,
) -> anyhow::Result<()>
where
    S: WebhookEventIngestionService,
{
    let consumer = KafkaEventConsumer::<WebhookEventIngestionConsumerGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<WebhookEventIngestionConsumerGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()
        .map_err(|error| {
            anyhow::anyhow!("failed to subscribe to webhook event topics: {error:?}")
        })?;
    let consumer = WebhookKafkaConsumer::new(consumer);
    tracing::info!(
        topics = ?DeclaredMacroEvent::topics(),
        group = WebhookEventIngestionConsumerGroup::GROUP_NAME,
        "webhook event consumer listening"
    );

    let mut shutdown = std::pin::pin!(shutdown);
    let mut skipped = SkippedOffsets::default();
    let mut skipped_commits = tokio::time::interval(SKIPPED_COMMIT_INTERVAL);
    skipped_commits.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                commit_skipped(&consumer, &mut skipped);
                tracing::info!("webhook event consumer shutting down");
                break;
            }
            _ = skipped_commits.tick() => commit_skipped(&consumer, &mut skipped),
            result = consumer.recv() => {
                let message = match result {
                    Ok(message) => message,
                    Err(e) => {
                        tracing::error!(error = ?e, "kafka receive error");
                        continue;
                    }
                };
                let kafka_message = &**message.inner();
                if skippable(&service, kafka_message.topic()).await {
                    skipped.skip(
                        kafka_message.topic(),
                        kafka_message.partition(),
                        kafka_message.offset(),
                    );
                    continue;
                }
                match message.decode_payload() {
                    Ok(event) => {
                        tracing::trace!(
                            partition = kafka_message.partition(),
                            offset = kafka_message.offset(),
                            "decoded broker event"
                        );
                        ingest_with_retry(
                            &service,
                            &event,
                            kafka_message.partition(),
                            kafka_message.offset(),
                        )
                        .await?;
                    }
                    // Undecodable messages are logged and skipped rather than
                    // wedging the partition on a poison message.
                    Err(e) => tracing::error!(
                        error = ?e,
                        topic = kafka_message.topic(),
                        partition = kafka_message.partition(),
                        offset = kafka_message.offset(),
                        "failed to decode broker event"
                    ),
                }

                // Commit only after the event was ingested or permanently
                // rejected: at-least-once, retried across restarts. It
                // carries any record skipped before it on its partition.
                skipped.covered(kafka_message.topic(), kafka_message.partition());
                commit_logged(&consumer, kafka_message);
            }
        }
    }

    Ok(())
}
