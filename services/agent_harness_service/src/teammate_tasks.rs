//! Keeps agent teammates' Tasks panes live, from the `macro.properties` and
//! `macro.documents` topics: a task's property set or changed (creating a
//! task sets its Assignees and Status, so creation arrives here too) or
//! removed, and a task renamed or deleted, become a [`TaskChange`] for
//! `team_agents`' [`TasksChangedPushes`], which tells the viewers of each
//! concerned agent's 1:1 DMs (`team_agent_tasks_changed`).
//!
//! Offsets are committed once a change is handled; a lookup that fails is
//! logged and skipped, as the pane reads its list again on its next load.

use document_sub_type::DocumentSubType;
use documents_core::events::{DocumentMacroEvent, DocumentTopicEvent};
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer, consumer_span, record_span_error};
use macro_event_broker_core::{
    MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use properties_core::events::{PropertyMacroEvent, PropertyTopicEvent};
use properties_types::EntityType;
use properties_types::service::property_value::PropertyValue;
use rdkafka::consumer::CommitMode;
use rdkafka::message::BorrowedMessage;
use system_properties_core::model::SystemPropertyKey;
use team_agents_core::tasks_changed::{
    TaskChange, TaskTeammates, TasksAudience, TasksChangedPushes,
};
use tokio_util::sync::CancellationToken;
use tracing::{Instrument as _, field::Empty};

mod pg;
#[cfg(test)]
mod test;

pub(crate) use pg::PgTaskTeammates;

/// Consumer group owning the offsets of teammate task pushes.
struct TeammateTasksConsumerGroup;

impl GroupName for TeammateTasksConsumerGroup {
    const GROUP_NAME: &'static str = "agent-teammate-tasks";
    // A change from before this consumer existed is on every list already.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

macro_event_broker_core::declare_topics!(TaskEvents: PropertyMacroEvent, DocumentMacroEvent);

type TasksKafkaAdapter = KafkaConsumerAdapter<TeammateTasksConsumerGroup, TaskEvents>;
type TasksConsumer = MacroEventConsumerService<TaskEvents, TasksKafkaAdapter>;

/// The task an event changed, if it changed one; `None` for anything else.
fn task_change(event: &TaskEvents) -> Option<TaskChange> {
    match event {
        TaskEvents::PropertyMacroEvent(event) => match &event.event().event {
            PropertyTopicEvent::EntityPropertyUpdated(updated)
                if updated.entity_type == EntityType::Task =>
            {
                // An Assignees change names who it removed as well as who
                // it added: both lists changed.
                let named_users =
                    if updated.property_definition_id == SystemPropertyKey::Assignees.uuid() {
                        [updated.previous_value.as_ref(), updated.value.as_ref()]
                            .into_iter()
                            .flat_map(assigned_users)
                            .collect()
                    } else {
                        Vec::new()
                    };
                Some(TaskChange {
                    task_id: updated.entity_id.clone(),
                    named_users,
                })
            }
            PropertyTopicEvent::EntityPropertyDeleted(deleted)
                if deleted.entity_type == EntityType::Task =>
            {
                Some(TaskChange {
                    task_id: deleted.entity_id.clone(),
                    named_users: Vec::new(),
                })
            }
            _ => None,
        },
        TaskEvents::DocumentMacroEvent(event) => match &event.event().event {
            // Any document's rename: only a task has assignees to find.
            DocumentTopicEvent::Updated(updated) if updated.document_name.is_some() => {
                Some(TaskChange {
                    task_id: updated.document_id.clone(),
                    named_users: Vec::new(),
                })
            }
            // A soft delete keeps the task's properties, so its assignees
            // are still found.
            DocumentTopicEvent::Deleted(deleted)
                if deleted.sub_type == Some(DocumentSubType::Task) =>
            {
                Some(TaskChange {
                    task_id: deleted.document_id.clone(),
                    named_users: Vec::new(),
                })
            }
            _ => None,
        },
    }
}

/// The users an Assignees value names.
fn assigned_users(value: Option<&PropertyValue>) -> Vec<String> {
    let Some(PropertyValue::EntityRef(references)) = value else {
        return Vec::new();
    };
    references
        .iter()
        .filter(|reference| reference.entity_type == EntityType::User)
        .map(|reference| reference.entity_id.clone())
        .collect()
}

/// Handle one event: push for the task it changed, if any.
async fn handle<Teammates: TaskTeammates, Audience: TasksAudience>(
    pushes: &TasksChangedPushes<Teammates, Audience>,
    event: &TaskEvents,
) {
    let Some(change) = task_change(event) else {
        return;
    };

    // Counts only: never the task's content or anyone's user id.
    let span = tracing::info_span!(
        "team_agent.tasks_changed",
        tasks_changed.named_users = change.named_users.len(),
        tasks_changed.teammates = Empty,
        tasks_changed.pushed_now = Empty,
        tasks_changed.delayed = Empty,
        tasks_changed.coalesced = Empty,
        otel.status_code = Empty,
        otel.status_description = Empty,
    );
    async {
        match pushes.changed(&change).await {
            Ok(changed) => {
                let span = tracing::Span::current();
                span.record("tasks_changed.teammates", changed.teammates);
                span.record("tasks_changed.pushed_now", changed.pushed_now);
                span.record("tasks_changed.delayed", changed.delayed);
                span.record("tasks_changed.coalesced", changed.coalesced);
            }
            Err(error) => {
                record_span_error(&tracing::Span::current(), &error);
                tracing::warn!(error = ?error, "skipping a task change's pushes");
            }
        }
    }
    .instrument(span)
    .await;
}

/// Consume task changes until `shutdown`, pushing to agents' DM viewers.
pub(crate) async fn run<Teammates: TaskTeammates, Audience: TasksAudience>(
    brokers: &str,
    pushes: TasksChangedPushes<Teammates, Audience>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let consumer = KafkaEventConsumer::<TeammateTasksConsumerGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<TeammateTasksConsumerGroup, ()>::new(consumer)
        .subscribe::<TaskEvents>()
        .map_err(|error| anyhow::anyhow!("failed to subscribe to task events: {error:?}"))?;
    let consumer = TasksConsumer::new(consumer);
    tracing::info!(
        topics = ?TaskEvents::topics(),
        group = TeammateTasksConsumerGroup::GROUP_NAME,
        "agent teammate tasks consumer listening"
    );
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return Ok(()),
            result = consumer.recv() => {
                let message = match result {
                    Ok(message) => message,
                    Err(error) => {
                        tracing::error!(error = ?error, "failed to receive a task event");
                        continue;
                    }
                };
                let kafka_message: &BorrowedMessage<'_> = message.inner();
                let span = consumer_span(kafka_message, TeammateTasksConsumerGroup::GROUP_NAME);
                async {
                    match message.decode_payload() {
                        Ok(event) => handle(&pushes, &event).await,
                        Err(error) => {
                            record_span_error(&tracing::Span::current(), &error);
                            tracing::error!(error = ?error, "dropping an undecodable task event");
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

fn commit(consumer: &TasksConsumer, message: &BorrowedMessage<'_>) {
    consumer
        .inner()
        .commit_message(message, CommitMode::Async)
        .inspect_err(|error| {
            tracing::warn!(error = ?error, "failed to commit teammate tasks offset");
        })
        .ok();
}
