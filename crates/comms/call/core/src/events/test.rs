use chrono::{DateTime, Utc};
use macro_event_broker_core::{Event, MacroEvent};
use macro_event_topics::{MacroCallsTopic, Topic};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use uuid::Uuid;

use super::*;

const CALL_ID: &str = "0198a1b2-c3d4-7e5f-8061-728394a5b6c7";
const CHANNEL_ID: &str = "3f6f8b0a-6f9f-4a3f-9c3a-2b1e5d4c7a90";
const EVENT_ID: &str = "01998a30-1a2b-7c3d-9e4f-5a6b7c8d9e0f";

fn uuid(value: &str) -> Uuid {
    Uuid::parse_str(value).expect("valid uuid")
}

fn user_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_string()).expect("valid user id")
}

fn timestamp(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("valid timestamp")
        .with_timezone(&Utc)
}

fn topic_events() -> Vec<(CallTopicEvent, Value)> {
    vec![
        (
            CallTopicEvent::Started(CallStartedMetadata {
                call_id: uuid(CALL_ID),
                channel_id: Some(uuid(CHANNEL_ID)),
                created_by: user_id("macro|creator@example.com"),
                created_at: timestamp("2026-07-27T18:01:02Z"),
                recording_enabled: true,
            }),
            json!({
                "event_type": "call.started",
                "metadata": {
                    "call_id": CALL_ID,
                    "channel_id": CHANNEL_ID,
                    "created_by": "macro|creator@example.com",
                    "created_at": "2026-07-27T18:01:02Z",
                    "recording_enabled": true,
                },
            }),
        ),
        (
            CallTopicEvent::RecordArchived(CallRecordArchivedMetadata {
                channel_thread: false,
                call_id: uuid(CALL_ID),
                channel_id: Some(uuid(CHANNEL_ID)),
                created_by: user_id("macro|creator@example.com"),
                started_at: timestamp("2026-07-27T18:01:02Z"),
                ended_at: timestamp("2026-07-27T18:03:07Z"),
                duration_ms: None,
                participant_count: 2,
                participants: vec![
                    user_id("macro|creator@example.com"),
                    user_id("macro|guest@example.com"),
                ],
                has_recording: true,
                archive_reason: CallArchiveReason::LastParticipantLeft,
            }),
            json!({
                "event_type": "call.record_archived",
                "metadata": {
                    "call_id": CALL_ID,
                    "channel_id": CHANNEL_ID,
                    "created_by": "macro|creator@example.com",
                    "started_at": "2026-07-27T18:01:02Z",
                    "ended_at": "2026-07-27T18:03:07Z",
                    "duration_ms": null,
                    "participant_count": 2,
                    "participants": ["macro|creator@example.com", "macro|guest@example.com"],
                    "has_recording": true,
                    "archive_reason": "last_participant_left",
                    "channel_thread": false,
                },
            }),
        ),
        (
            CallTopicEvent::RecordUpdated(CallRecordUpdatedMetadata {
                call_id: uuid(CALL_ID),
                channel_id: Some(uuid(CHANNEL_ID)),
                actor_user_id: Some(user_id("macro|editor@example.com")),
                custom_name: Some("Weekly planning".to_string()),
                share_with_team: None,
            }),
            json!({
                "event_type": "call.record_updated",
                "metadata": {
                    "call_id": CALL_ID,
                    "channel_id": CHANNEL_ID,
                    "actor_user_id": "macro|editor@example.com",
                    "custom_name": "Weekly planning",
                    "share_with_team": null,
                },
            }),
        ),
        (
            CallTopicEvent::RecordDeleted(CallRecordDeletedMetadata {
                call_id: uuid(CALL_ID),
                channel_id: Some(uuid(CHANNEL_ID)),
                actor_user_id: None,
            }),
            json!({
                "event_type": "call.record_deleted",
                "metadata": {
                    "call_id": CALL_ID,
                    "channel_id": CHANNEL_ID,
                    "actor_user_id": null,
                },
            }),
        ),
        (
            CallTopicEvent::RecordSummarized(CallRecordSummarizedMetadata {
                call_id: uuid(CALL_ID),
                channel_id: Some(uuid(CHANNEL_ID)),
                ai_name_generated: true,
            }),
            json!({
                "event_type": "call.record_summarized",
                "metadata": {
                    "call_id": CALL_ID,
                    "channel_id": CHANNEL_ID,
                    "ai_name_generated": true,
                },
            }),
        ),
        (
            CallTopicEvent::RecordingReady(CallRecordingReadyMetadata {
                call_id: uuid(CALL_ID),
                channel_id: Some(uuid(CHANNEL_ID)),
            }),
            json!({
                "event_type": "call.recording_ready",
                "metadata": {
                    "call_id": CALL_ID,
                    "channel_id": CHANNEL_ID,
                },
            }),
        ),
        (
            CallTopicEvent::ListViewersUpdated(CallListViewersUpdatedMetadata {
                call_id: uuid(CALL_ID),
                change: CallListChange::Updated,
                viewers: vec![user_id("macro|viewer@example.com")],
            }),
            json!({
                "event_type": "call.list_viewers_updated",
                "metadata": {
                    "call_id": CALL_ID,
                    "change": "updated",
                    "viewers": ["macro|viewer@example.com"],
                },
            }),
        ),
        (
            CallTopicEvent::RecordImported(CallRecordImportedMetadata {
                call_id: uuid(CALL_ID),
                owner: user_id("macro|owner@example.com"),
            }),
            json!({
                "event_type": "call.record_imported",
                "metadata": {
                    "call_id": CALL_ID,
                    "owner": "macro|owner@example.com",
                },
            }),
        ),
    ]
}

fn macro_events() -> Vec<CallMacroEvent> {
    topic_events()
        .into_iter()
        .map(|(event, _)| match event {
            CallTopicEvent::Started(metadata) => CallMacroEvent::started(metadata),
            CallTopicEvent::RecordArchived(metadata) => CallMacroEvent::record_archived(metadata),
            CallTopicEvent::RecordUpdated(metadata) => CallMacroEvent::record_updated(metadata),
            CallTopicEvent::RecordDeleted(metadata) => CallMacroEvent::record_deleted(metadata),
            CallTopicEvent::ListViewersUpdated(metadata) => {
                CallMacroEvent::list_viewers_updated(metadata)
            }
            CallTopicEvent::RecordSummarized(metadata) => {
                CallMacroEvent::record_summarized(metadata)
            }
            CallTopicEvent::RecordingReady(metadata) => CallMacroEvent::recording_ready(metadata),
            CallTopicEvent::RecordImported(metadata) => CallMacroEvent::record_imported(metadata),
        })
        .collect()
}

#[test]
fn every_variant_has_exact_json_envelope() {
    let event_id = uuid(EVENT_ID);

    for (event, expected_payload) in topic_events() {
        let mut expected = expected_payload;
        let object = expected.as_object_mut().expect("expected object");
        object.insert("event_id".to_string(), json!(EVENT_ID));
        object.insert("schema_version".to_string(), json!(1));

        assert_eq!(
            serde_json::to_value(Event::with_event_id(event_id, event))
                .expect("serializable event"),
            expected
        );
    }
}

#[test]
fn every_variant_round_trips() {
    for original in macro_events() {
        let payload = serde_json::to_vec(original.event()).expect("serializable event");
        let decoded = CallMacroEvent::decode(original.key(), &payload).expect("decodable event");

        assert_eq!(decoded.key(), CALL_ID);
        assert_eq!(decoded.event(), original.event());
        assert_eq!(decoded.topic(), MacroCallsTopic::TOPIC_STR);
        assert_eq!(decoded.topic(), "macro.calls");
    }
}

#[test]
fn constructors_use_calls_topic_bare_call_id_key_and_schema_version_one() {
    for event in macro_events() {
        assert_eq!(event.key(), CALL_ID);
        assert!(!event.key().starts_with("call|"));
        assert_eq!(event.topic(), "macro.calls");
        assert_eq!(event.event().schema_version, 1);
    }
}

#[test]
fn archived_events_published_before_participants_decode_without_them() {
    let payload = json!({
        "event_id": EVENT_ID,
        "schema_version": 1,
        "event_type": "call.record_archived",
        "metadata": {
            "call_id": CALL_ID,
            "channel_id": CHANNEL_ID,
            "created_by": "macro|creator@example.com",
            "started_at": "2026-07-27T18:01:02Z",
            "ended_at": "2026-07-27T18:03:07Z",
            "duration_ms": 125_000,
            "participant_count": 3,
            "has_recording": false,
            "archive_reason": "room_finished",
        },
    });
    let decoded = CallMacroEvent::decode(CALL_ID, &serde_json::to_vec(&payload).unwrap())
        .expect("decodable event");
    let CallTopicEvent::RecordArchived(metadata) = &decoded.event().event else {
        panic!("expected an archived call");
    };
    assert_eq!(metadata.participant_count, 3);
    assert!(metadata.participants.is_empty());
}

#[test]
fn archive_reasons_use_exact_wire_names() {
    assert_eq!(
        serde_json::to_value(CallArchiveReason::LastParticipantLeft)
            .expect("serializable archive reason"),
        "last_participant_left"
    );
    assert_eq!(
        serde_json::to_value(CallArchiveReason::RoomFinished).expect("serializable archive reason"),
        "room_finished"
    );
}

#[test]
fn metadata_excludes_private_call_content_and_locations() {
    let forbidden_fields = [
        "transcript",
        "transcript_text",
        "summary",
        "summary_text",
        "recording_url",
        "recording_key",
        "share_permission",
    ];

    for event in macro_events() {
        let value = serde_json::to_value(event.event()).expect("serializable event");
        let metadata = &value["metadata"];

        for field in forbidden_fields {
            assert!(
                !contains_field(metadata, field),
                "metadata included {field}"
            );
        }
    }
}

fn contains_field(value: &Value, field: &str) -> bool {
    match value {
        Value::Object(object) => {
            object.contains_key(field) || object.values().any(|value| contains_field(value, field))
        }
        Value::Array(values) => values.iter().any(|value| contains_field(value, field)),
        _ => false,
    }
}

mod access {
    use super::*;
    use macro_event_broker_core::access::{Access, Audience, EntityType, PublicEvent, Stage};

    fn call_id() -> Uuid {
        Uuid::parse_str(CALL_ID).unwrap()
    }

    fn channel_id() -> Uuid {
        Uuid::parse_str(CHANNEL_ID).unwrap()
    }

    fn actor() -> MacroUserIdStr<'static> {
        MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap()
    }

    fn public(event: &CallTopicEvent) -> PublicEvent<'_, CallRecordPublicEvent> {
        match event.access().unwrap() {
            Access::Public(public) => public,
            Access::Internal { reason } => panic!("expected public, got {reason}"),
        }
    }

    fn deleted(channel_id: Option<Uuid>) -> CallTopicEvent {
        CallTopicEvent::RecordDeleted(CallRecordDeletedMetadata {
            call_id: call_id(),
            channel_id,
            actor_user_id: Some(actor()),
        })
    }

    #[test]
    fn record_updates_and_imports_reach_the_call_in_preview() {
        let events = [
            CallTopicEvent::RecordUpdated(CallRecordUpdatedMetadata {
                call_id: call_id(),
                channel_id: Some(channel_id()),
                actor_user_id: Some(actor()),
                custom_name: Some("Standup".to_owned()),
                share_with_team: Some(true),
            }),
            CallTopicEvent::RecordImported(CallRecordImportedMetadata {
                call_id: call_id(),
                owner: actor(),
            }),
        ];
        for event in &events {
            let public = public(event);
            assert_eq!(
                public.audience,
                Audience::Entity {
                    entity_type: EntityType::Call,
                    entity_id: CALL_ID.to_owned(),
                }
            );
            assert_eq!(public.entity.entity_id, CALL_ID);
            assert_eq!(public.stage, Stage::Preview);
            assert_eq!(
                serde_json::to_value(public.payload.as_ref()).unwrap()["event_type"],
                public.name
            );
        }
    }

    #[test]
    fn record_updated_payload_names_what_changed_without_values() {
        let event = CallTopicEvent::RecordUpdated(CallRecordUpdatedMetadata {
            call_id: call_id(),
            channel_id: None,
            actor_user_id: Some(actor()),
            custom_name: Some("Standup".to_owned()),
            share_with_team: Some(false),
        });
        assert_eq!(
            serde_json::to_value(public(&event).payload.as_ref()).unwrap(),
            json!({
                "event_type": "call.record_updated",
                "metadata": {
                    "call_id": CALL_ID,
                    "channel_id": null,
                    "actor_user_id": "macro|owner@example.com",
                    "changes": ["name", "team_sharing"],
                },
            })
        );
    }

    #[test]
    fn a_deleted_record_reaches_its_channel_or_nobody() {
        let event = deleted(Some(channel_id()));
        let public = public(&event);
        assert_eq!(
            public.audience,
            Audience::Entity {
                entity_type: EntityType::Channel,
                entity_id: CHANNEL_ID.to_owned(),
            }
        );
        assert_eq!(public.entity.entity_type.as_str(), "call");
        assert_eq!(
            serde_json::to_value(public.payload.as_ref()).unwrap(),
            json!({
                "event_type": "call.record_deleted",
                "metadata": {
                    "call_id": CALL_ID,
                    "channel_id": CHANNEL_ID,
                    "actor_user_id": "macro|owner@example.com",
                },
            })
        );

        assert!(matches!(
            deleted(None).access().unwrap(),
            Access::Internal { .. }
        ));
    }

    #[test]
    fn a_list_viewer_batch_stays_internal() {
        let event = CallTopicEvent::ListViewersUpdated(CallListViewersUpdatedMetadata {
            call_id: Uuid::parse_str(CALL_ID).unwrap(),
            change: CallListChange::Updated,
            viewers: vec![MacroUserIdStr::try_from("macro|viewer@example.com".to_owned()).unwrap()],
        });
        assert!(matches!(event.access().unwrap(), Access::Internal { .. }));
    }

    #[cfg(feature = "inbound")]
    #[test]
    fn public_payload_has_a_schema() {
        use utoipa::ToSchema as _;
        assert_eq!(CallRecordPublicEvent::name(), "CallRecordPublicEvent");
    }
}
