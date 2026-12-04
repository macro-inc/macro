use chrono::{DateTime, Utc};
use properties_core::events::{
    EntityPropertyDeletedMetadata, EntityPropertyUpdatedMetadata, PropertyTopicEvent,
};
use properties_types::EntityType;
use properties_types::service::property_value::PropertyValue;
use system_properties_core::model::{StatusOption, SystemPropertyKey};
use uuid::Uuid;

use super::{TaskClosed, task_closed};

const TASK: &str = "00000000-0000-0000-0000-00000000a5c1";

fn at(text: &str) -> DateTime<Utc> {
    text.parse().expect("test instant")
}

fn status(option: Uuid) -> Option<PropertyValue> {
    Some(PropertyValue::SelectOption(vec![option]))
}

fn updated(
    entity_type: EntityType,
    definition: Uuid,
    previous_value: Option<PropertyValue>,
    value: Option<PropertyValue>,
) -> PropertyTopicEvent {
    PropertyTopicEvent::EntityPropertyUpdated(EntityPropertyUpdatedMetadata {
        entity_property_id: Uuid::from_u128(1),
        entity_id: TASK.to_owned(),
        entity_type,
        property_definition_id: definition,
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        source: None,
        inherited_from_project: None,
        value,
        previous_value,
        updated_at: at("2026-12-03T15:00:00Z"),
    })
}

fn closed() -> Option<TaskClosed> {
    Some(TaskClosed {
        task_id: TASK.to_owned(),
        closed_at: at("2026-12-03T15:00:00Z"),
    })
}

#[test]
fn a_task_set_to_completed_or_canceled_closes_at_the_change() {
    for option in [StatusOption::COMPLETED_UUID, StatusOption::CANCELED_UUID] {
        assert_eq!(
            task_closed(&updated(
                EntityType::Task,
                SystemPropertyKey::STATUS_UUID,
                status(StatusOption::IN_PROGRESS_UUID),
                status(option),
            )),
            closed(),
        );
    }
    assert_eq!(
        task_closed(&updated(
            EntityType::Task,
            SystemPropertyKey::STATUS_UUID,
            None,
            status(StatusOption::COMPLETED_UUID),
        )),
        closed(),
        "a writer that could not read the previous Status still closes the task",
    );
}

#[test]
fn reopening_resaving_or_another_property_closes_nothing() {
    let ignored = [
        updated(
            EntityType::Task,
            SystemPropertyKey::STATUS_UUID,
            status(StatusOption::COMPLETED_UUID),
            status(StatusOption::IN_PROGRESS_UUID),
        ),
        updated(
            EntityType::Task,
            SystemPropertyKey::STATUS_UUID,
            status(StatusOption::COMPLETED_UUID),
            status(StatusOption::COMPLETED_UUID),
        ),
        updated(
            EntityType::Task,
            SystemPropertyKey::STATUS_UUID,
            status(StatusOption::COMPLETED_UUID),
            None,
        ),
        updated(
            EntityType::Task,
            SystemPropertyKey::PRIORITY_UUID,
            None,
            status(StatusOption::COMPLETED_UUID),
        ),
        updated(
            EntityType::Document,
            SystemPropertyKey::STATUS_UUID,
            None,
            status(StatusOption::COMPLETED_UUID),
        ),
        PropertyTopicEvent::EntityPropertyDeleted(EntityPropertyDeletedMetadata {
            entity_property_id: Uuid::from_u128(1),
            entity_id: TASK.to_owned(),
            entity_type: EntityType::Task,
            property_definition_id: SystemPropertyKey::STATUS_UUID,
            actor_user_id: None,
            actor: None,
            on_behalf_of: None,
        }),
    ];
    for event in &ignored {
        assert_eq!(task_closed(event), None, "{event:?}");
    }
}
