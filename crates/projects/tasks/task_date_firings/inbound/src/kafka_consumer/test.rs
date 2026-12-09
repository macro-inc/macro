use chrono::{DateTime, Utc};
use properties_core::events::{
    EntityPropertiesClearedMetadata, EntityPropertyDeletedMetadata, EntityPropertyUpdatedMetadata,
    PropertyTopicEvent,
};
use properties_types::EntityType;
use properties_types::service::property_value::PropertyValue;
use properties_types::shared::DateValue;
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

use super::date_change;
use task_date_firings_core::models::{DateChange, ScheduledDate, TaskDate, TaskDateKind};

const TASK: Uuid = Uuid::from_u128(0x7a5c);

fn at(text: &str) -> DateTime<Utc> {
    text.parse().expect("test instant")
}

fn updated(
    entity_type: EntityType,
    definition: Uuid,
    value: Option<PropertyValue>,
) -> PropertyTopicEvent {
    PropertyTopicEvent::EntityPropertyUpdated(EntityPropertyUpdatedMetadata {
        entity_property_id: Uuid::from_u128(1),
        entity_id: TASK.to_string(),
        entity_type,
        property_definition_id: definition,
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        source: None,
        inherited_from_project: None,
        value,
        previous_value: None,
        updated_at: at("2026-12-01T10:00:00Z"),
    })
}

#[test]
fn a_due_or_start_date_set_on_a_task_by_anyone_is_scheduled() {
    let due = DateValue::with_time(at("2026-12-05T15:00:00Z"));
    let start = DateValue::new(at("2026-12-04T05:00:00Z"));

    assert_eq!(
        date_change(&updated(
            EntityType::Task,
            SystemPropertyKey::DUE_DATE_UUID,
            Some(PropertyValue::Date(due)),
        )),
        Some(DateChange::Set(ScheduledDate {
            task_id: TASK,
            kind: TaskDateKind::Due,
            date: TaskDate::new(at("2026-12-05T15:00:00Z"), true),
            set_at: at("2026-12-01T10:00:00Z"),
        }))
    );
    assert_eq!(
        date_change(&updated(
            EntityType::Task,
            SystemPropertyKey::START_DATE_UUID,
            Some(PropertyValue::Date(start)),
        )),
        Some(DateChange::Set(ScheduledDate {
            task_id: TASK,
            kind: TaskDateKind::Start,
            date: TaskDate::new(at("2026-12-04T05:00:00Z"), false),
            set_at: at("2026-12-01T10:00:00Z"),
        }))
    );
}

#[test]
fn a_date_emptied_or_deleted_is_cleared() {
    let PropertyTopicEvent::EntityPropertyUpdated(mut emptied) =
        updated(EntityType::Task, SystemPropertyKey::DUE_DATE_UUID, None)
    else {
        unreachable!("an update event");
    };
    emptied.previous_value = Some(PropertyValue::Date(DateValue::with_time(at(
        "2026-12-05T15:00:00Z",
    ))));
    let emptied = PropertyTopicEvent::EntityPropertyUpdated(emptied);
    let deleted = PropertyTopicEvent::EntityPropertyDeleted(EntityPropertyDeletedMetadata {
        entity_property_id: Uuid::from_u128(1),
        entity_id: TASK.to_string(),
        entity_type: EntityType::Task,
        property_definition_id: SystemPropertyKey::START_DATE_UUID,
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
    });
    let all = PropertyTopicEvent::EntityPropertiesCleared(EntityPropertiesClearedMetadata {
        entity_id: TASK.to_string(),
        entity_type: EntityType::Task,
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
    });

    assert_eq!(
        date_change(&emptied),
        Some(DateChange::Cleared {
            task_id: TASK,
            kind: TaskDateKind::Due,
            set_at: Some(at("2026-12-01T10:00:00Z")),
        })
    );
    assert_eq!(
        date_change(&deleted),
        Some(DateChange::Cleared {
            task_id: TASK,
            kind: TaskDateKind::Start,
            set_at: None,
        })
    );
    assert_eq!(
        date_change(&all),
        Some(DateChange::AllCleared { task_id: TASK })
    );
}

#[test]
fn other_properties_and_entities_change_nothing() {
    let date = Some(PropertyValue::Date(DateValue::new(at(
        "2026-12-05T05:00:00Z",
    ))));

    assert_eq!(
        date_change(&updated(
            EntityType::Task,
            SystemPropertyKey::STATUS_UUID,
            date.clone()
        )),
        None
    );
    assert_eq!(
        date_change(&updated(
            EntityType::Initiative,
            SystemPropertyKey::DUE_DATE_UUID,
            date
        )),
        None
    );
}

#[test]
fn a_date_saved_again_unchanged_changes_nothing() {
    let due = Some(PropertyValue::Date(DateValue::with_time(at(
        "2026-12-05T15:00:00Z",
    ))));
    let PropertyTopicEvent::EntityPropertyUpdated(mut data) = updated(
        EntityType::Task,
        SystemPropertyKey::DUE_DATE_UUID,
        due.clone(),
    ) else {
        unreachable!("an update event");
    };
    data.previous_value = due;

    assert_eq!(
        date_change(&PropertyTopicEvent::EntityPropertyUpdated(data)),
        None
    );
}
