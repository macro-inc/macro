use uuid::Uuid;

use super::*;
use crate::shared::status::{EffectiveStatus, StatusLifecycle};
use crate::{
    api::PropertyOptionResponse,
    service::property_option::{PropertyOption, PropertyOptionValue},
};

#[test]
fn status_option_metadata_has_only_category_and_lifecycle_on_the_wire() {
    let metadata = crate::shared::status::StatusOptionMetadata {
        category: crate::shared::status::StatusCategory::Completed,
        lifecycle: crate::shared::status::StatusLifecycle::Retired,
    };
    assert_eq!(
        serde_json::to_value(metadata).unwrap(),
        serde_json::json!({"category": "completed", "lifecycle": "retired"})
    );
}

#[test]
fn categories_keep_completion_distinct_from_closed_and_active_work() {
    assert!(StatusCategory::Completed.is_completed());
    assert!(StatusCategory::Completed.is_closed());
    assert!(!StatusCategory::Canceled.is_completed());
    assert!(StatusCategory::Canceled.is_closed());
    assert!(StatusCategory::Started.is_active_work());
    assert!(StatusCategory::InReview.is_active_work());
    assert!(!StatusCategory::Backlog.is_active_work());
    assert!(StatusCategory::Backlog.is_unresolved());
    assert!(StatusCategory::Unstarted.is_unresolved());
    assert!(!StatusCategory::Canceled.is_unresolved());
}

#[test]
fn hidden_and_retired_options_keep_identity_and_category_without_becoming_selectable() {
    let id = BuiltinTaskStatus::Completed.uuid();
    let hidden = EffectiveStatus::new(
        id,
        StatusCategory::Completed,
        StatusLifecycle::Active,
        false,
        true,
        true,
    );
    assert_eq!(hidden.id, id);
    assert_eq!(hidden.category, StatusCategory::Completed);
    assert!(hidden.is_builtin);
    assert!(!hidden.is_selectable);
    let hidden_category = EffectiveStatus::new(
        id,
        StatusCategory::Completed,
        StatusLifecycle::Active,
        true,
        false,
        true,
    );
    assert!(!hidden_category.is_selectable);
    let retired = EffectiveStatus::new(
        id,
        StatusCategory::Completed,
        StatusLifecycle::Retired,
        true,
        true,
        true,
    );
    assert!(!retired.is_selectable);
    let active = EffectiveStatus::new(
        id,
        StatusCategory::Completed,
        StatusLifecycle::Active,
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
        status_metadata: crate::shared::status::StatusOptionMetadata::from_stored_category(Some(
            "started",
        )),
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
        StatusCategory::Started
    );
    assert_eq!(
        known.status_metadata.as_ref().unwrap().lifecycle,
        StatusLifecycle::Active
    );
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
    assert!(json.get("status").is_none());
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
        (BuiltinTaskStatus::Backlog, 6, StatusCategory::Backlog),
        (BuiltinTaskStatus::NotStarted, 1, StatusCategory::Unstarted),
        (BuiltinTaskStatus::InProgress, 2, StatusCategory::Started),
        (BuiltinTaskStatus::InReview, 3, StatusCategory::InReview),
        (BuiltinTaskStatus::Completed, 4, StatusCategory::Completed),
        (BuiltinTaskStatus::Canceled, 5, StatusCategory::Canceled),
        (BuiltinTaskStatus::Duplicate, 7, StatusCategory::Canceled),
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
            Some(StatusCategory::Completed),
        ),
        (
            BuiltinTaskStatus::COMPLETED_UUID,
            "started",
            Some(StatusCategory::Started),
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
            status_metadata: crate::shared::status::StatusOptionMetadata::from_stored_category(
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
