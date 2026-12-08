//! Durable event intake, independent of routine execution. Records are processed
//! serially: no later offset can be committed past an unfinished admission.

#[cfg(test)]
mod test;

use std::future::Future;
use std::time::Duration;

use call_core::events::CallMacroEvent;
use channels_core::broker_events::ChannelMacroEvent;
use documents_core::events::DocumentMacroEvent;
use email_core::events::EmailMacroEvent;
use github_core::broker::GithubWebhookMacroEvent;
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer};
use macro_event_broker_core::{
    EventBrokerError, EventConsumer, MacroEvent as _, MacroEventCollection as _,
    MacroEventConsumerService, MessageWrapper,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use messages_core::events::{MessageMacroEvent, MessageTopicEvent};
use properties_core::events::PropertyMacroEvent;
use rdkafka::consumer::CommitMode;
use rdkafka::message::{BorrowedMessage, Message};
use rootcause::Report;
use tracing::Instrument as _;

use scheduled_action_core::event_runs::{EventIngestion, EventIngestionResult};
use scheduled_action_core::event_trigger::{EventPayload, IncomingEvent, MessageFact};

macro_event_broker_core::declare_topics!(
    DeclaredMacroEvent: DocumentMacroEvent,
    ChannelMacroEvent,
    MessageMacroEvent,
    PropertyMacroEvent,
    EmailMacroEvent,
    CallMacroEvent,
    GithubWebhookMacroEvent
);

struct ScheduledActionEventIngestionGroup;

impl GroupName for ScheduledActionEventIngestionGroup {
    const GROUP_NAME: &'static str = "scheduled-action-event-ingestion";
    // Topics such as `macro.messages`, `macro.calls` and `macro.github_webhooks` joined this group's
    // subscription with no committed offset; starting at their head avoids
    // replaying each topic's retention.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

type ScheduledActionKafkaAdapter =
    KafkaConsumerAdapter<ScheduledActionEventIngestionGroup, DeclaredMacroEvent>;

const MAX_INGEST_ATTEMPTS: u8 = 5;
// Four delays (1+2+4+8 seconds) before the fifth and final attempt.
const INGEST_RETRY_BASE_DELAY: Duration = Duration::from_secs(1);

// Transport-only seam: tests exercise the same receive/admit/commit loop without
// a broker. The domain sees only EventIngestion, never Kafka delivery controls.
trait CommittingConsumer: EventConsumer<DeclaredMacroEvent> {
    fn commit(&self, message: &Self::MessageType<'_>) -> Result<(), Report>;
}

impl CommittingConsumer for ScheduledActionKafkaAdapter {
    fn commit(
        &self,
        message: &macro_event_broker_inbound::KafkaMessage<BorrowedMessage<'_>>,
    ) -> Result<(), Report> {
        // Async commits only report enqueueing, not broker acknowledgment. Stop
        // on a synchronous commit failure and let a fresh consumer redeliver.
        self.commit_message(message, CommitMode::Sync)
    }
}

fn incoming_event(event: DeclaredMacroEvent) -> IncomingEvent {
    match event {
        DeclaredMacroEvent::DocumentMacroEvent(event) => {
            let envelope = event.event();
            IncomingEvent {
                event_id: envelope.event_id,
                schema_version: envelope.schema_version,
                routine_id: envelope.routine_id,
                cascade: envelope.cascade,
                agent_correlation_id: envelope.agent_correlation_id,
                payload: EventPayload::Document(envelope.event.clone()),
            }
        }
        DeclaredMacroEvent::ChannelMacroEvent(event) => {
            let envelope = event.event();
            IncomingEvent {
                event_id: envelope.event_id,
                schema_version: envelope.schema_version,
                routine_id: envelope.routine_id,
                cascade: envelope.cascade,
                agent_correlation_id: envelope.agent_correlation_id,
                payload: EventPayload::Channel(envelope.event.clone()),
            }
        }
        DeclaredMacroEvent::MessageMacroEvent(event) => {
            let envelope = event.event();
            IncomingEvent {
                event_id: envelope.event_id,
                schema_version: envelope.schema_version,
                routine_id: envelope.routine_id,
                cascade: envelope.cascade,
                agent_correlation_id: envelope.agent_correlation_id,
                payload: EventPayload::Message(message_fact(&envelope.event)),
            }
        }
        DeclaredMacroEvent::PropertyMacroEvent(event) => {
            let envelope = event.event();
            IncomingEvent {
                event_id: envelope.event_id,
                schema_version: envelope.schema_version,
                routine_id: envelope.routine_id,
                cascade: envelope.cascade,
                agent_correlation_id: envelope.agent_correlation_id,
                payload: EventPayload::Property(envelope.event.clone()),
            }
        }
        DeclaredMacroEvent::EmailMacroEvent(event) => {
            let envelope = event.event();
            IncomingEvent {
                event_id: envelope.event_id,
                schema_version: envelope.schema_version,
                routine_id: envelope.routine_id,
                cascade: envelope.cascade,
                agent_correlation_id: envelope.agent_correlation_id,
                payload: EventPayload::Email(envelope.event.clone()),
            }
        }
        DeclaredMacroEvent::CallMacroEvent(event) => {
            let envelope = event.event();
            IncomingEvent {
                event_id: envelope.event_id,
                schema_version: envelope.schema_version,
                routine_id: envelope.routine_id,
                cascade: envelope.cascade,
                agent_correlation_id: envelope.agent_correlation_id,
                payload: EventPayload::Call(envelope.event.clone()),
            }
        }
        DeclaredMacroEvent::GithubWebhookMacroEvent(event) => {
            let envelope = event.event();
            IncomingEvent {
                event_id: envelope.event_id,
                schema_version: envelope.schema_version,
                routine_id: envelope.routine_id,
                cascade: envelope.cascade,
                agent_correlation_id: envelope.agent_correlation_id,
                payload: EventPayload::Github(envelope.event.clone()),
            }
        }
    }
}

fn message_fact(event: &MessageTopicEvent) -> MessageFact {
    match event {
        MessageTopicEvent::Posted(data) => MessageFact::Posted(data.clone()),
        MessageTopicEvent::Mentioned(data) => MessageFact::Mentioned(data.clone()),
        MessageTopicEvent::Patched(data) => MessageFact::Patched(data.clone()),
        MessageTopicEvent::AttachmentCreated(data) => MessageFact::AttachmentCreated(data.clone()),
        MessageTopicEvent::Deleted(_)
        | MessageTopicEvent::AttachmentRemoved(_)
        | MessageTopicEvent::ReactionAdded(_)
        | MessageTopicEvent::ReactionRemoved(_) => MessageFact::Other,
    }
}

fn decode_rejection(error: &EventBrokerError) -> &'static str {
    match error {
        EventBrokerError::UnsupportedSchemaVersion { .. } => "unsupported_schema",
        EventBrokerError::MissingMessageKey => "missing_key",
        EventBrokerError::MissingMessagePayload => "missing_payload",
        EventBrokerError::UnknownTopic(_) => "unsupported_topic",
        _ => "malformed_or_unsupported_payload",
    }
}

async fn ingest_with_retry(
    service: &impl EventIngestion,
    event: &IncomingEvent,
    base_delay: Duration,
) -> Result<(), Report> {
    for attempt in 1..=MAX_INGEST_ATTEMPTS {
        if attempt > 1 {
            tokio::time::sleep(base_delay * (1 << (attempt - 2))).await;
        }
        match service.ingest(event).await {
            Ok(EventIngestionResult::Admitted { inserted }) => {
                tracing::info!(attempt, inserted, outcome = "admitted", "event admitted");
                return Ok(());
            }
            Ok(EventIngestionResult::Rejected(reason)) => {
                tracing::info!(
                    attempt,
                    reason = %reason,
                    outcome = "permanent_reject",
                    "event rejected by ingestion"
                );
                return Ok(());
            }
            Err(_) => {
                // Reports can contain payloads or database values. Only emit
                // the classification, never the underlying admission error.
                tracing::warn!(
                    attempt,
                    outcome = "transient_failure",
                    "event admission failed"
                );
            }
        }
    }
    Err(rootcause::report!("event admission retries exhausted"))
}

async fn process_message<C: CommittingConsumer>(
    consumer: &C,
    service: &impl EventIngestion,
    message: &MessageWrapper<C::MessageType<'_>, DeclaredMacroEvent>,
    base_delay: Duration,
) -> Result<(), Report> {
    match message.decode_payload() {
        Ok(event) => {
            let event = incoming_event(event);
            tracing::Span::current()
                .record("macro.event.id", tracing::field::display(event.event_id));
            ingest_with_retry(service, &event, base_delay).await?;
        }
        Err(error) => {
            // Serde errors can include attacker-controlled strings. Do not log
            // the error itself, message key, or raw payload.
            tracing::warn!(
                reason = decode_rejection(&error),
                outcome = "permanent_reject",
                "broker record rejected"
            );
        }
    }
    consumer
        .commit(message.inner())
        .map_err(|_| rootcause::report!("event offset commit failed"))?;
    tracing::info!(outcome = "committed", records = 1, "event offset committed");
    Ok(())
}

async fn consume<C>(
    consumer: C,
    service: impl EventIngestion,
    shutdown: impl Future<Output = ()> + Send,
    base_delay: Duration,
) -> Result<(), Report>
where
    C: CommittingConsumer,
    for<'a> C::MessageType<'a>: std::ops::Deref,
    for<'a> <C::MessageType<'a> as std::ops::Deref>::Target: Message + Sized,
{
    let consumer = MacroEventConsumerService::new(consumer);
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        let message = tokio::select! {
            biased;
            _ = &mut shutdown => return Ok(()),
            result = consumer.recv() => {
                result.map_err(|_| rootcause::report!("event consumer receive failed"))?
            }
        };
        let span = kafka_util::consumer_span(
            &**message.inner(),
            ScheduledActionEventIngestionGroup::GROUP_NAME,
        );
        let result = tokio::select! {
            biased;
            _ = &mut shutdown => {
                tracing::info!(parent: &span, outcome = "cancelled_uncommitted", "event intake stopped");
                // Dropping admission can leave partial durable fan-out. Exit,
                // never continue this consumer; redelivery deduplicates it.
                return Ok(());
            }
            result = process_message(consumer.inner(), &service, &message, base_delay)
                .instrument(span.clone()) => result,
        };
        result.inspect_err(|_| {
            kafka_util::record_span_error(&span, "event intake stopped without advancing");
            tracing::error!(parent: &span, outcome = "fatal", "event intake stopped without advancing");
        })?;
    }
}

/// Consume exactly the declared topics under a dedicated durable group.
///
/// Only durable admission or a permanent rejection permits committing. Admission
/// errors get five attempts with bounded exponential backoff. Exhausted retries,
/// receive errors, and commit failures are fatal: restart with a fresh consumer,
/// not the old in-memory position. Shutdown also drops the consumer without
/// committing unfinished admission. Partial fan-out is safe to redeliver through
/// the ingestion port's durable deduplication contract.
pub async fn run_scheduled_action_event_consumer(
    brokers: &str,
    service: impl EventIngestion,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), Report> {
    let consumer = KafkaEventConsumer::<ScheduledActionEventIngestionGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<ScheduledActionEventIngestionGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()?;
    tracing::info!(
        topics = ?DeclaredMacroEvent::topics(),
        group = ScheduledActionEventIngestionGroup::GROUP_NAME,
        "scheduled action event consumer listening"
    );
    consume(consumer, service, shutdown, INGEST_RETRY_BASE_DELAY).await
}
