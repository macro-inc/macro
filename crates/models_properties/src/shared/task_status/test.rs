use uuid::Uuid;

use super::*;
use crate::{
    api::PropertyOptionResponse,
    service::property_option::{PropertyOption, PropertyOptionValue},
};

#[test]
fn categories_keep_completion_distinct_from_closed_and_active_work() {
    assert!(TaskStatusCategory::Completed.is_completed());
    assert!(TaskStatusCategory::Completed.is_closed());
    assert!(!TaskStatusCategory::Canceled.is_completed());
    assert!(TaskStatusCategory::Canceled.is_closed());
    assert!(TaskStatusCategory::Started.is_active_work());
    assert!(TaskStatusCategory::InReview.is_active_work());
    assert!(!TaskStatusCategory::Backlog.is_active_work());
    assert!(TaskStatusCategory::Backlog.is_unresolved());
    assert!(TaskStatusCategory::Unstarted.is_unresolved());
    assert!(!TaskStatusCategory::Canceled.is_unresolved());
}

#[test]
fn hidden_and_retired_options_keep_identity_and_category_without_becoming_selectable() {
    let id = BuiltinTaskStatus::Completed.uuid();
    let hidden = EffectiveTaskStatus::new(
        id,
        TaskStatusCategory::Completed,
        TaskStatusLifecycle::Active,
        false,
        true,
        true,
    );
    assert_eq!(hidden.id, id);
    assert_eq!(hidden.category, TaskStatusCategory::Completed);
    assert!(hidden.is_builtin);
    assert!(!hidden.is_selectable);
    let hidden_category = EffectiveTaskStatus::new(
        id,
        TaskStatusCategory::Completed,
        TaskStatusLifecycle::Active,
        true,
        false,
        true,
    );
    assert!(!hidden_category.is_selectable);
    let retired = EffectiveTaskStatus::new(
        id,
        TaskStatusCategory::Completed,
        TaskStatusLifecycle::Retired,
        true,
        true,
        true,
    );
    assert!(!retired.is_selectable);
    let active = EffectiveTaskStatus::new(
        id,
        TaskStatusCategory::Completed,
        TaskStatusLifecycle::Active,
        true,
        true,
        true,
    );
    assert!(active.is_selectable);
}

#[test]
fn only_known_builtin_options_get_metadata_and_unknown_ids_remain_unchanged() {
    let now = chrono::Utc::now();
    let status_definition_id = Uuid::from_u128(0x00000001_0000_0000_0000_000000000002);
    let known: PropertyOptionResponse = PropertyOption {
        status_metadata: EffectiveTaskStatus::builtin(
            BuiltinTaskStatus::IN_PROGRESS_UUID,
            status_definition_id,
        ),
        id: BuiltinTaskStatus::InProgress.uuid(),
        property_definition_id: status_definition_id,
        display_order: 1,
        value: PropertyOptionValue::String("In Progress".into()),
        color: None,
        created_at: now,
        updated_at: now,
    }
    .into();
    assert_eq!(
        known.status_metadata.as_ref().unwrap().category,
        TaskStatusCategory::Started
    );
    assert!(known.status_metadata.as_ref().unwrap().is_selectable);
    let unknown_id = Uuid::from_u128(99);
    let unknown: PropertyOptionResponse = PropertyOption {
        status_metadata: None,
        id: unknown_id,
        property_definition_id: status_definition_id,
        display_order: 2,
        value: PropertyOptionValue::String("Unknown".into()),
        color: None,
        created_at: now,
        updated_at: now,
    }
    .into();
    let json = serde_json::to_value(&unknown).unwrap();
    assert_eq!(json["id"], unknown_id.to_string());
    assert!(json.get("statusMetadata").is_none());
    let unrelated: PropertyOptionResponse = PropertyOption {
        status_metadata: None,
        id: BuiltinTaskStatus::Completed.uuid(),
        property_definition_id: Uuid::from_u128(88),
        display_order: 0,
        value: PropertyOptionValue::String("Other".into()),
        color: None,
        created_at: now,
        updated_at: now,
    }
    .into();
    assert!(unrelated.status_metadata.is_none());
}

#[test]
fn builtin_ids_and_categories_remain_stable_with_backlog() {
    let expected = [
        (BuiltinTaskStatus::Backlog, 6, TaskStatusCategory::Backlog),
        (
            BuiltinTaskStatus::NotStarted,
            1,
            TaskStatusCategory::Unstarted,
        ),
        (
            BuiltinTaskStatus::InProgress,
            2,
            TaskStatusCategory::Started,
        ),
        (BuiltinTaskStatus::InReview, 3, TaskStatusCategory::InReview),
        (
            BuiltinTaskStatus::Completed,
            4,
            TaskStatusCategory::Completed,
        ),
        (BuiltinTaskStatus::Canceled, 5, TaskStatusCategory::Canceled),
    ];
    for (builtin, suffix, category) in expected {
        assert_eq!(
            builtin.uuid(),
            Uuid::from_u128(0x00000001_0000_0000_0002_000000000000 + suffix)
        );
        assert_eq!(BuiltinTaskStatus::from_uuid(builtin.uuid()), Some(builtin));
        assert_eq!(builtin.category(), category);
    }
    assert_eq!(BuiltinTaskStatus::from_uuid(Uuid::from_u128(6)), None);
}

#[test]
fn stored_category_metadata_survives_option_response_conversion() {
    for (id, category, expected) in [
        (
            Uuid::from_u128(99),
            "completed",
            Some(TaskStatusCategory::Completed),
        ),
        (
            BuiltinTaskStatus::COMPLETED_UUID,
            "started",
            Some(TaskStatusCategory::Started),
        ),
        (Uuid::from_u128(100), "future_category", None),
    ] {
        let now = chrono::Utc::now();
        let option = PropertyOption {
            id,
            property_definition_id: BuiltinTaskStatus::DEFINITION_UUID,
            display_order: 0,
            value: PropertyOptionValue::String("Display name does not classify work".into()),
            color: None,
            status_metadata: EffectiveTaskStatus::from_stored_category(
                id,
                BuiltinTaskStatus::DEFINITION_UUID,
                Some(category),
            ),
            created_at: now,
            updated_at: now,
        };
        let response: PropertyOptionResponse = option.into();
        assert_eq!(response.id, id);
        assert_eq!(
            response.status_metadata.map(|status| status.category),
            expected
        );
    }
}
