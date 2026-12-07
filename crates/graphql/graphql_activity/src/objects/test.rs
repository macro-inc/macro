use chrono::{NaiveDate, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;
use uuid::Uuid;
use {
    activity_core::Action, activity_core::CallStart, activity_core::PropertyChange,
    activity_core::RecordedAction,
};
use {activity_core::models::TimeLog, activity_core::models::TimeLogSource};

use super::*;

fn actor() -> activity_core::Actor<'static> {
    activity_core::Actor::new_from_user(
        MacroUserIdStr::try_from("macro|teo@example.com".to_string()).expect("valid user id"),
    )
}

fn record(action: RecordedAction) -> ActivityRecord {
    ActivityRecord {
        agent_correlation_id: None,
        agent_verb: None,
        id: Uuid::from_u128(1),
        actor: actor(),
        subject_id: "macro|teo@example.com".to_string(),
        entity_type: activity_core::EntityType::Document,
        entity_id: "doc-1".to_string(),
        action,
        occurred_at: Utc::now(),
    }
}

#[test]
fn records_map_to_reference_fields() {
    let event = GraphqlActivityEvent::from(record(RecordedAction::Known(Action::Edited)));

    assert_eq!(event.id.as_str(), Uuid::from_u128(1).to_string());
    assert_eq!(event.actor_id, "macro|teo@example.com");
    assert_eq!(event.subject_id, "macro|teo@example.com");
    assert!(event.entity_type == GraphqlEntityType::Document);
    assert_eq!(event.entity_id.as_str(), "doc-1");
    assert!(matches!(event.action, GraphqlActivityAction::Edited(_)));
}

#[test]
fn payload_actions_carry_their_payload_fields() {
    let event = GraphqlActivityEvent::from(record(RecordedAction::Known(Action::PropertyChanged(
        PropertyChange {
            property: "prop-1".to_string(),
            from: None,
            to: Some(json!("Done")),
        },
    ))));
    match event.action {
        GraphqlActivityAction::PropertyChanged(change) => {
            assert_eq!(change.property, "prop-1");
            assert!(change.from.is_none());
            assert_eq!(change.to.map(|value| value.0), Some(json!("Done")));
        }
        other => panic!("expected PropertyChanged, got {}", type_name(&other)),
    }

    let event = GraphqlActivityEvent::from(record(RecordedAction::Known(Action::CallStarted(
        CallStart {
            call_id: "call-1".to_string(),
        },
    ))));
    match event.action {
        GraphqlActivityAction::CallStarted(start) => assert_eq!(start.call_id.as_str(), "call-1"),
        other => panic!("expected CallStarted, got {}", type_name(&other)),
    }
}

#[test]
fn logged_time_carries_its_length_day_and_source() {
    let event =
        GraphqlActivityEvent::from(record(RecordedAction::Known(Action::TimeLogged(TimeLog {
            minutes: 90,
            entry_date: NaiveDate::from_ymd_opt(2026, 11, 20).expect("valid date"),
            source: TimeLogSource::Timer,
        }))));

    assert_eq!(event.action_tag, "time_logged");
    match event.action {
        GraphqlActivityAction::TimeLogged(logged) => {
            assert_eq!(logged.minutes, 90);
            assert_eq!(logged.entry_date, "2026-11-20");
            assert_eq!(logged.source, GraphqlActivityTimeLogSource::Timer);
        }
        other => panic!("expected TimeLogged, got {}", type_name(&other)),
    }
}

#[test]
fn a_merge_names_the_merged_records_and_the_values_it_dropped() {
    let event = GraphqlActivityEvent::from(record(RecordedAction::Known(Action::RecordMerged(
        activity_core::models::RecordMerge {
            merge_id: Uuid::nil(),
            merged: vec![activity_core::models::MergedRecordName {
                id: "0199b1f2-3e22-75b2-97eb-d9c6b91accb1".to_string(),
                name: Some("Old Co".to_string()),
            }],
            dropped: vec![activity_core::models::DroppedPropertyValue {
                property: "0199b1f2-3e22-75b2-97eb-d9c6b91accb2".to_string(),
                record: "0199b1f2-3e22-75b2-97eb-d9c6b91accb1".to_string(),
                value: json!({ "type": "String", "value": "Silver" }),
            }],
        },
    ))));

    assert_eq!(event.action_tag, "record_merged");
    match event.action {
        GraphqlActivityAction::RecordMerged(merge) => {
            assert_eq!(merge.merged.len(), 1);
            assert_eq!(
                merge.merged[0].id.as_str(),
                "0199b1f2-3e22-75b2-97eb-d9c6b91accb1"
            );
            assert_eq!(merge.merged[0].name.as_deref(), Some("Old Co"));
            assert_eq!(merge.dropped.len(), 1);
            assert_eq!(
                merge.dropped[0].value.0,
                json!({ "type": "String", "value": "Silver" })
            );
        }
        other => panic!("expected RecordMerged, got {}", type_name(&other)),
    }
}

#[test]
fn a_form_response_reads_as_responded() {
    let event = GraphqlActivityEvent::from(ActivityRecord {
        entity_type: activity_core::EntityType::Form,
        entity_id: "0199b1f2-3e22-75b2-97eb-d9c6b91accb0".to_string(),
        ..record(RecordedAction::Known(Action::Responded))
    });

    assert!(event.entity_type == GraphqlEntityType::Form);
    match event.action {
        GraphqlActivityAction::Responded(_) => {}
        other => panic!("expected Responded, got {}", type_name(&other)),
    }
}

#[test]
fn unknown_actions_surface_their_raw_row() {
    let event = GraphqlActivityEvent::from(record(RecordedAction::Unknown {
        tag: "transmogrified".to_string(),
        payload: Some(json!({ "into": "a newt" })),
    }));
    match event.action {
        GraphqlActivityAction::Unknown(unknown) => {
            assert_eq!(unknown.tag, "transmogrified");
            assert_eq!(
                unknown.payload.map(|value| value.0),
                Some(json!({ "into": "a newt" }))
            );
        }
        other => panic!("expected Unknown, got {}", type_name(&other)),
    }
}

fn type_name(action: &GraphqlActivityAction) -> &'static str {
    match action {
        GraphqlActivityAction::Created(_) => "Created",
        GraphqlActivityAction::Edited(_) => "Edited",
        GraphqlActivityAction::Opened(_) => "Opened",
        GraphqlActivityAction::Deleted(_) => "Deleted",
        GraphqlActivityAction::Messaged(_) => "Messaged",
        GraphqlActivityAction::Sent(_) => "Sent",
        GraphqlActivityAction::Responded(_) => "Responded",
        GraphqlActivityAction::PropertyChanged(_) => "PropertyChanged",
        GraphqlActivityAction::ParticipantAdded(_) => "ParticipantAdded",
        GraphqlActivityAction::ParticipantRemoved(_) => "ParticipantRemoved",
        GraphqlActivityAction::CallStarted(_) => "CallStarted",
        GraphqlActivityAction::TaskAdded(_) => "TaskAdded",
        GraphqlActivityAction::TaskRemoved(_) => "TaskRemoved",
        GraphqlActivityAction::TimeLogged(_) => "TimeLogged",
        GraphqlActivityAction::RecordMerged(_) => "RecordMerged",
        GraphqlActivityAction::Unknown(_) => "Unknown",
    }
}
