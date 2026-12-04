//! Releases a closed task's planned sessions, from `macro.properties`, under a
//! consumer group of its own: a task closes when its Status becomes Completed
//! or Canceled, whoever set it, and the sessions everyone planned on it that
//! had not started by then go. Time logged on it stays.
//!
//! Records are handled one at a time and marked handled after the release;
//! the client commits the marks every second. A release that keeps failing
//! stops the consumer, which the host restarts from the last committed mark
//! (from the partition's end on one with none yet: the group starts at
//! `Latest`); releasing a task twice removes nothing more.

use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, Utc};
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer};
use macro_event_broker_core::{
    MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use properties_core::events::{PropertyMacroEvent, PropertyTopicEvent};
use properties_types::EntityType;
use properties_types::service::property_value::PropertyValue;
use rootcause::Report;
use system_properties_core::model::{StatusOption, SystemPropertyKey};
use tracing::Instrument as _;

use time_tracking_core::service::planned::PlannedSessionService;

#[cfg(test)]
mod test;

struct PlannedSessionsGroup;

impl GroupName for PlannedSessionsGroup {
    const GROUP_NAME: &'static str = "time-tracking-planned-sessions";
    // Tasks closed before the group existed keep their sessions.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

macro_event_broker_core::declare_topics!(DeclaredMacroEvent: PropertyMacroEvent);

type PlannedSessionsKafkaAdapter = KafkaConsumerAdapter<PlannedSessionsGroup, DeclaredMacroEvent>;

const MAX_ATTEMPTS: u32 = 5;
// Four delays (1+2+4+8 seconds) before the fifth and last attempt.
const RETRY_BASE_DELAY: Duration = Duration::from_secs(1);

/// A task whose Status a property event set to Completed or Canceled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskClosed {
    /// The task.
    pub task_id: String,
    /// When its Status was set.
    pub closed_at: DateTime<Utc>,
}

/// The task a property event closed, if it closed one. A Status saved again
/// unchanged closes nothing.
pub fn task_closed(event: &PropertyTopicEvent) -> Option<TaskClosed> {
    let PropertyTopicEvent::EntityPropertyUpdated(data) = event else {
        return None;
    };
    if data.entity_type != EntityType::Task
        || data.property_definition_id != SystemPropertyKey::STATUS_UUID
        || data.value == data.previous_value
        || !is_closed(data.value.as_ref())
    {
        return None;
    }
    Some(TaskClosed {
        task_id: data.entity_id.clone(),
        closed_at: data.updated_at,
    })
}

fn is_closed(status: Option<&PropertyValue>) -> bool {
    matches!(
        status,
        Some(PropertyValue::SelectOption(options))
            if options.iter().any(|option| {
                *option == StatusOption::COMPLETED_UUID || *option == StatusOption::CANCELED_UUID
            })
    )
}

async fn release_with_retry<S: PlannedSessionService>(
    sessions: &S,
    closed: &TaskClosed,
    base_delay: Duration,
) -> Result<(), Report> {
    for attempt in 1..=MAX_ATTEMPTS {
        if attempt > 1 {
            tokio::time::sleep(base_delay * (1 << (attempt - 2))).await;
        }
        match sessions
            .release_task_sessions(&closed.task_id, closed.closed_at)
            .await
        {
            Ok(_) => return Ok(()),
            Err(error) => {
                tracing::warn!(attempt, error = ?error, "closed task's sessions not released");
            }
        }
    }
    Err(rootcause::report!(
        "closed task's session release retries exhausted"
    ))
}

/// Consume property events, releasing each closed task's sessions through
/// `sessions`, until `shutdown`. Returns an error when receiving or
/// releasing keeps failing; the caller starts a fresh consumer, which resumes
/// from the last committed mark (from the partition's end on one with none
/// yet).
pub async fn run_task_close_consumer<S: PlannedSessionService>(
    brokers: &str,
    sessions: &S,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), Report> {
    let consumer = KafkaEventConsumer::<PlannedSessionsGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<PlannedSessionsGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()?;
    let consumer: MacroEventConsumerService<DeclaredMacroEvent, PlannedSessionsKafkaAdapter> =
        MacroEventConsumerService::new(consumer);
    tracing::info!(
        topics = ?DeclaredMacroEvent::topics(),
        group = PlannedSessionsGroup::GROUP_NAME,
        "planned session release consumer listening"
    );
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        let message = tokio::select! {
            biased;
            _ = &mut shutdown => return Ok(()),
            result = consumer.recv() => {
                result.map_err(|_| rootcause::report!("planned session consumer receive failed"))?
            }
        };
        let span = kafka_util::consumer_span(&**message.inner(), PlannedSessionsGroup::GROUP_NAME);
        let handled = async {
            let closed = match message.decode_payload() {
                Ok(DeclaredMacroEvent::PropertyMacroEvent(event)) => {
                    let envelope = event.event();
                    tracing::Span::current()
                        .record("macro.event.id", tracing::field::display(envelope.event_id));
                    task_closed(&envelope.event)
                }
                // The decode error can quote the payload; it stays out of the
                // span and the log.
                Err(_) => {
                    kafka_util::record_span_error(
                        &tracing::Span::current(),
                        "undecodable property event",
                    );
                    tracing::warn!(outcome = "undecodable", "property event skipped");
                    None
                }
            };
            if let Some(closed) = closed {
                release_with_retry(sessions, &closed, RETRY_BASE_DELAY).await?;
            }
            consumer.inner().mark_handled(message.inner());
            Ok::<_, Report>(())
        };
        let result = tokio::select! {
            biased;
            _ = &mut shutdown => return Ok(()),
            result = handled.instrument(span.clone()) => result,
        };
        result.inspect_err(|_| {
            kafka_util::record_span_error(
                &span,
                "planned session consumer stopped without advancing",
            );
        })?;
    }
}
