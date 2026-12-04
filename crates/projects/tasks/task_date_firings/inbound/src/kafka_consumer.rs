//! Keeps the schedule current from `macro.properties`, under a consumer group
//! of its own: every write to a task's dates counts, whoever made it, so this
//! can't share routines' event intake, which keeps only people's actions.
//!
//! Records are handled one at a time and marked handled after the schedule
//! took them; the client commits the marks every second. A change the
//! schedule keeps failing on stops the consumer, which the host restarts from
//! the last committed mark (from the partition's end on one with none yet:
//! the group starts at `Latest`); applying a change twice is harmless.

use std::future::Future;
use std::time::Duration;

use chrono::Utc;
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer};
use macro_event_broker_core::{
    MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use properties_core::events::{PropertyMacroEvent, PropertyTopicEvent};
use properties_types::EntityType;
use properties_types::service::property_value::PropertyValue;
use rootcause::Report;
use tracing::Instrument as _;
use uuid::Uuid;

use task_date_firings_core::models::{DateChange, ScheduledDate, TaskDate, TaskDateKind};
use task_date_firings_core::ports::FiringRepo;
use task_date_firings_core::schedule::DateSchedule;

#[cfg(test)]
mod test;

struct TaskDateFiringsGroup;

impl GroupName for TaskDateFiringsGroup {
    const GROUP_NAME: &'static str = "task-date-firings";
    // Dates set before the group existed come from the migration's backfill.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

macro_event_broker_core::declare_topics!(DeclaredMacroEvent: PropertyMacroEvent);

type FiringsKafkaAdapter = KafkaConsumerAdapter<TaskDateFiringsGroup, DeclaredMacroEvent>;

const MAX_ATTEMPTS: u32 = 5;
// Four delays (1+2+4+8 seconds) before the fifth and last attempt.
const RETRY_BASE_DELAY: Duration = Duration::from_secs(1);

/// The change a property event makes to a task's dates, if any.
pub fn date_change(event: &PropertyTopicEvent) -> Option<DateChange> {
    match event {
        PropertyTopicEvent::EntityPropertyUpdated(data) => {
            let (task_id, kind) = task_date(
                &data.entity_type,
                &data.entity_id,
                data.property_definition_id,
            )?;
            // Saved again unchanged: the date set before still stands, and a
            // newer set time would make a firing not yet swept look set after
            // its moment.
            if data.value == data.previous_value {
                return None;
            }
            Some(match &data.value {
                Some(PropertyValue::Date(value)) => DateChange::Set(ScheduledDate {
                    task_id,
                    kind,
                    date: TaskDate::from(*value),
                    set_at: data.updated_at,
                }),
                _ => DateChange::Cleared {
                    task_id,
                    kind,
                    set_at: Some(data.updated_at),
                },
            })
        }
        PropertyTopicEvent::EntityPropertyDeleted(data) => {
            let (task_id, kind) = task_date(
                &data.entity_type,
                &data.entity_id,
                data.property_definition_id,
            )?;
            Some(DateChange::Cleared {
                task_id,
                kind,
                set_at: None,
            })
        }
        PropertyTopicEvent::EntityPropertiesCleared(data) => {
            if data.entity_type != EntityType::Task {
                return None;
            }
            let task_id = Uuid::parse_str(&data.entity_id).ok()?;
            Some(DateChange::AllCleared { task_id })
        }
        PropertyTopicEvent::Created(_)
        | PropertyTopicEvent::Deleted(_)
        | PropertyTopicEvent::OptionCreated(_)
        | PropertyTopicEvent::OptionUpdated(_)
        | PropertyTopicEvent::OptionDeleted(_) => None,
    }
}

fn task_date(
    entity_type: &EntityType,
    entity_id: &str,
    definition_id: Uuid,
) -> Option<(Uuid, TaskDateKind)> {
    if *entity_type != EntityType::Task {
        return None;
    }
    let kind = TaskDateKind::of_property(definition_id)?;
    Some((Uuid::parse_str(entity_id).ok()?, kind))
}

async fn apply_with_retry<R: FiringRepo>(
    schedule: &DateSchedule<R>,
    change: DateChange,
    base_delay: Duration,
) -> Result<(), Report> {
    for attempt in 1..=MAX_ATTEMPTS {
        if attempt > 1 {
            tokio::time::sleep(base_delay * (1 << (attempt - 2))).await;
        }
        match schedule.apply(change, Utc::now()).await {
            Ok(_) => return Ok(()),
            Err(error) => {
                tracing::warn!(attempt, error = ?error, "task date change not scheduled");
            }
        }
    }
    Err(rootcause::report!("task date change retries exhausted"))
}

/// Consume property events into `schedule` until `shutdown`. Returns an error
/// when receiving or scheduling keeps failing; the caller starts a fresh
/// consumer, which resumes from the last committed mark (from the
/// partition's end on one with none yet).
pub async fn run_task_date_consumer<R: FiringRepo>(
    brokers: &str,
    schedule: &DateSchedule<R>,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), Report> {
    let consumer = KafkaEventConsumer::<TaskDateFiringsGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<TaskDateFiringsGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()?;
    let consumer: MacroEventConsumerService<DeclaredMacroEvent, FiringsKafkaAdapter> =
        MacroEventConsumerService::new(consumer);
    tracing::info!(
        topics = ?DeclaredMacroEvent::topics(),
        group = TaskDateFiringsGroup::GROUP_NAME,
        "task date firings consumer listening"
    );
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        let message = tokio::select! {
            biased;
            _ = &mut shutdown => return Ok(()),
            result = consumer.recv() => {
                result.map_err(|_| rootcause::report!("task date consumer receive failed"))?
            }
        };
        let span = kafka_util::consumer_span(&**message.inner(), TaskDateFiringsGroup::GROUP_NAME);
        let handled = async {
            let change = match message.decode_payload() {
                Ok(DeclaredMacroEvent::PropertyMacroEvent(event)) => {
                    let envelope = event.event();
                    tracing::Span::current()
                        .record("macro.event.id", tracing::field::display(envelope.event_id));
                    date_change(&envelope.event)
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
            if let Some(change) = change {
                apply_with_retry(schedule, change, RETRY_BASE_DELAY).await?;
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
            kafka_util::record_span_error(&span, "task date consumer stopped without advancing");
        })?;
    }
}
