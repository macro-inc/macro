use macro_event_broker_core::access::EventAccess as _;
use macro_event_broker_core::{Event, MacroEvent as _, TopicEvent};
use model_owner::Owner;
use serde_json::{Value, json};
use shared_types::document::FileType;
use uuid::Uuid;

use super::{
    DocumentContentUploadedMetadata, DocumentCopiedMetadata, DocumentCreatedMetadata,
    DocumentInteractionMetadata, DocumentMacroEvent, DocumentPurgedMetadata,
    DocumentSyncContentUpdatedMetadata, DocumentTopicEvent, DocumentUpdatedMetadata,
    InteractionReason,
};

const DOCUMENT_ID: &str = "11111111-1111-1111-1111-111111111111";

fn owner() -> Owner {
    Owner::from_principal_str("macro|owner@example.com").expect("valid owner")
}

fn assert_wire_round_trip(event: Event<DocumentTopicEvent>, expected: Value) {
    assert_eq!(
        serde_json::to_value(&event).expect("event serializes"),
        expected
    );

    let decoded: Event<DocumentTopicEvent> =
        serde_json::from_value(expected).expect("event deserializes");
    assert_eq!(decoded, event);
}

#[test]
fn owner_bearing_events_round_trip_all_owner_kinds_as_strings() {
    for principal in [
        "macro|owner@example.com",
        "bot|00000000-0000-0000-0000-000000000001",
        "01998a30-1a2b-7c3d-9e4f-5a6b7c8d9e0f",
    ] {
        let owner = Owner::from_principal_str(principal).unwrap();
        let events = [
            DocumentTopicEvent::Created(DocumentCreatedMetadata {
                document_id: DOCUMENT_ID.to_string(),
                owner: owner.clone(),
                actor: None,
                on_behalf_of: None,
                document_name: "notes".to_string(),
                file_type: None,
                project_id: None,
                sub_type: None,
                created_at: None,
            }),
            DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
                is_task: None,
                appearance_change: None,
                document_id: DOCUMENT_ID.to_string(),
                owner: owner.clone(),
                actor_user_id: None,
                actor: None,
                on_behalf_of: None,
                document_name: None,
                previous_project_id: None,
                project_id: None,
                file_type: None,
                share_permission_updated: false,
                lost_access: Vec::new(),
            }),
            DocumentTopicEvent::ContentUploaded(DocumentContentUploadedMetadata {
                document_id: DOCUMENT_ID.to_string(),
                owner: owner.clone(),
                file_type: FileType::Pdf,
                document_version_id: None,
            }),
            DocumentTopicEvent::Copied(DocumentCopiedMetadata {
                document_id: DOCUMENT_ID.to_string(),
                source_document_id: "source-document".to_string(),
                source_version_id: None,
                owner,
                actor: None,
                on_behalf_of: None,
                document_name: "copy".to_string(),
                file_type: None,
                project_id: None,
                sub_type: None,
            }),
        ];
        for event in events {
            let envelope = Event::with_event_id(Uuid::from_u128(1), event);
            let payload = serde_json::to_value(&envelope).unwrap();
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["metadata"]["owner"], principal);
            let decoded =
                DocumentMacroEvent::decode(DOCUMENT_ID, &serde_json::to_vec(&payload).unwrap())
                    .expect("all owner kinds decode through the broker");
            assert_eq!(decoded.event(), &envelope);
        }
    }
}

#[test]
fn content_uploaded_serializes_to_the_exact_envelope() {
    let event = Event::with_event_id(
        Uuid::from_u128(1),
        DocumentTopicEvent::ContentUploaded(DocumentContentUploadedMetadata {
            document_id: DOCUMENT_ID.to_string(),
            owner: owner(),
            file_type: FileType::Pdf,
            document_version_id: Some("convert".to_string()),
        }),
    );

    assert_wire_round_trip(
        event,
        json!({
            "event_id": "00000000-0000-0000-0000-000000000001",
            "schema_version": 1,
            "event_type": "document.content_uploaded",
            "metadata": {
                "document_id": DOCUMENT_ID,
                "owner": "macro|owner@example.com",
                "file_type": "pdf",
                "document_version_id": "convert",
            },
        }),
    );
}

#[test]
fn sync_content_updated_serializes_to_the_exact_envelope() {
    let event = Event::with_event_id(
        Uuid::from_u128(2),
        DocumentTopicEvent::SyncContentUpdated(DocumentSyncContentUpdatedMetadata {
            editors: Vec::new(),
            document_id: DOCUMENT_ID.to_string(),
            file_type: FileType::Md,
            document_version_id: None,
            actor: None,
            on_behalf_of: None,
        }),
    );

    assert_wire_round_trip(
        event,
        json!({
            "event_id": "00000000-0000-0000-0000-000000000002",
            "schema_version": 1,
            "event_type": "document.sync_content_updated",
            "metadata": {
                "document_id": DOCUMENT_ID,
                "file_type": "md",
                "document_version_id": null,
            },
        }),
    );
}

#[test]
fn purged_serializes_to_the_exact_envelope() {
    let event = Event::with_event_id(
        Uuid::from_u128(3),
        DocumentTopicEvent::Purged(DocumentPurgedMetadata {
            document_id: DOCUMENT_ID.to_string(),
        }),
    );

    assert_wire_round_trip(
        event,
        json!({
            "event_id": "00000000-0000-0000-0000-000000000003",
            "schema_version": 1,
            "event_type": "document.purged",
            "metadata": {
                "document_id": DOCUMENT_ID,
            },
        }),
    );
}

#[test]
fn optional_document_versions_support_present_and_absent_values() {
    let events = [
        DocumentTopicEvent::ContentUploaded(DocumentContentUploadedMetadata {
            document_id: DOCUMENT_ID.to_string(),
            owner: owner(),
            file_type: FileType::Pdf,
            document_version_id: None,
        }),
        DocumentTopicEvent::SyncContentUpdated(DocumentSyncContentUpdatedMetadata {
            editors: Vec::new(),
            document_id: DOCUMENT_ID.to_string(),
            file_type: FileType::Md,
            document_version_id: Some("snapshot-7".to_string()),
            actor: None,
            on_behalf_of: None,
        }),
    ];

    let content_uploaded = serde_json::to_value(&events[0]).expect("event serializes");
    assert_eq!(
        content_uploaded["metadata"]["document_version_id"],
        Value::Null
    );

    let sync_content_updated = serde_json::to_value(&events[1]).expect("event serializes");
    assert_eq!(
        sync_content_updated["metadata"]["document_version_id"],
        "snapshot-7"
    );

    for event in events {
        let payload = serde_json::to_vec(&event).expect("event serializes");
        let decoded: DocumentTopicEvent =
            serde_json::from_slice(&payload).expect("event deserializes");
        assert_eq!(decoded, event);
    }
}

#[test]
fn search_event_constructors_use_the_document_key_and_schema_v1() {
    assert_eq!(<DocumentTopicEvent as TopicEvent>::SCHEMA_VERSION, 1);

    let content_metadata = DocumentContentUploadedMetadata {
        document_id: DOCUMENT_ID.to_string(),
        owner: owner(),
        file_type: FileType::Pdf,
        document_version_id: Some("version-1".to_string()),
    };
    let content_uploaded =
        DocumentMacroEvent::content_uploaded(DOCUMENT_ID, content_metadata.clone());
    assert_eq!(content_uploaded.key(), DOCUMENT_ID);
    assert_eq!(content_uploaded.event().schema_version, 1);
    assert_eq!(
        &content_uploaded.event().event,
        &DocumentTopicEvent::ContentUploaded(content_metadata)
    );

    let sync_metadata = DocumentSyncContentUpdatedMetadata {
        editors: Vec::new(),
        document_id: DOCUMENT_ID.to_string(),
        file_type: FileType::Md,
        document_version_id: None,
        actor: None,
        on_behalf_of: None,
    };
    let sync_content_updated =
        DocumentMacroEvent::sync_content_updated(DOCUMENT_ID, sync_metadata.clone());
    assert_eq!(sync_content_updated.key(), DOCUMENT_ID);
    assert_eq!(sync_content_updated.event().schema_version, 1);
    assert_eq!(
        &sync_content_updated.event().event,
        &DocumentTopicEvent::SyncContentUpdated(sync_metadata)
    );

    let purged_metadata = DocumentPurgedMetadata {
        document_id: DOCUMENT_ID.to_string(),
    };
    let purged = DocumentMacroEvent::purged(DOCUMENT_ID, purged_metadata.clone());
    assert_eq!(purged.key(), DOCUMENT_ID);
    assert_eq!(purged.event().schema_version, 1);
    assert_eq!(
        &purged.event().event,
        &DocumentTopicEvent::Purged(purged_metadata)
    );
}

#[test]
fn created_events_without_attribution_still_decode() {
    // Frozen pre-attribution v1 payload, not generated by the current serializer.
    let payload = include_bytes!("fixtures/document_created_v1.json");
    let decoded = DocumentMacroEvent::decode(DOCUMENT_ID, payload)
        .expect("pre-attribution created event decodes through the broker");
    assert_eq!(decoded.event().schema_version, 1);
    let expected: Value = serde_json::from_slice(payload).unwrap();
    assert_eq!(serde_json::to_value(decoded.event()).unwrap(), expected);

    match &decoded.event().event {
        DocumentTopicEvent::Created(metadata) => {
            assert_eq!(
                metadata.owner,
                Owner::from_principal_str("macro|owner@example.com").unwrap()
            );
            assert_eq!(metadata.actor, None);
            assert_eq!(metadata.on_behalf_of, None);
        }
        other => panic!("expected created, got {other:?}"),
    }
}

#[test]
fn existing_v1_document_events_still_decode() {
    let payload = json!({
        "event_id": "00000000-0000-0000-0000-000000000004",
        "schema_version": 1,
        "event_type": "document.interaction",
        "metadata": {
            "document_id": DOCUMENT_ID,
            "reason": "edited",
        },
    });

    let decoded = DocumentMacroEvent::decode(
        DOCUMENT_ID,
        &serde_json::to_vec(&payload).expect("payload serializes"),
    )
    .expect("existing v1 event decodes");

    assert_eq!(decoded.key(), DOCUMENT_ID);
    assert_eq!(decoded.event().schema_version, 1);
    assert_eq!(decoded.event().event_id, Uuid::from_u128(4));
    assert_eq!(
        &decoded.event().event,
        &DocumentTopicEvent::Interaction(DocumentInteractionMetadata {
            document_id: DOCUMENT_ID.to_string(),
            reason: InteractionReason::Edited,
        })
    );
}

#[test]
fn sync_extract_drops_invalid_attribution_strings() {
    let metadata = DocumentSyncContentUpdatedMetadata::from_extract(
        DOCUMENT_ID.to_string(),
        FileType::Md,
        None,
        Some("not-an-actor".to_string()),
        Some("also-not-a-user".to_string()),
    );
    assert_eq!(metadata.actor, None);
    assert_eq!(metadata.on_behalf_of, None);
}

mod access {
    use super::*;
    use crate::events::{DocumentChangePublicEvent, DocumentPublicEvent, DocumentSyncEditor};
    use activity_core::Actor;
    use macro_event_broker_core::access::{Access, Audience, EntityType, PublicEvent, Stage};
    use macro_user_id::user_id::MacroUserIdStr;

    fn user(id: &str) -> MacroUserIdStr<'static> {
        MacroUserIdStr::try_from(id.to_owned()).unwrap()
    }

    fn public(event: &DocumentTopicEvent) -> PublicEvent<'_, DocumentPublicEvent> {
        match event.access().unwrap() {
            Access::Public(public) => public,
            Access::Internal { reason } => panic!("expected public, got {reason}"),
        }
    }

    fn document_audience() -> Audience {
        Audience::Entity {
            entity_type: EntityType::Document,
            entity_id: DOCUMENT_ID.to_owned(),
        }
    }

    fn appearance_update() -> DocumentTopicEvent {
        DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
            is_task: None,
            appearance_change: Some([
                entity_kind::EntityAppearance::default(),
                entity_kind::EntityAppearance::default(),
            ]),
            document_id: DOCUMENT_ID.to_owned(),
            owner: owner(),
            actor_user_id: Some(user("macro|editor@example.com")),
            actor: None,
            on_behalf_of: None,
            document_name: None,
            previous_project_id: None,
            project_id: None,
            file_type: None,
            share_permission_updated: false,
            lost_access: Vec::new(),
        })
    }

    #[test]
    fn uploads_and_sync_snapshots_are_one_preview_content_change() {
        let upload = DocumentTopicEvent::ContentUploaded(DocumentContentUploadedMetadata {
            document_id: DOCUMENT_ID.to_owned(),
            owner: owner(),
            file_type: FileType::Pdf,
            document_version_id: Some("v2".to_owned()),
        });
        let public = public(&upload);
        assert_eq!(public.name, "document.content_changed");
        assert_eq!(public.stage, Stage::Preview);
        assert_eq!(public.audience, document_audience());
        assert_eq!(
            serde_json::to_value(public.payload.as_ref()).unwrap(),
            json!({
                "event_type": "document.content_changed",
                "metadata": {
                    "document_id": DOCUMENT_ID,
                    "document_version_id": "v2",
                    "editors": [],
                },
            })
        );

        let snapshot = DocumentTopicEvent::SyncContentUpdated(DocumentSyncContentUpdatedMetadata {
            document_id: DOCUMENT_ID.to_owned(),
            file_type: FileType::Md,
            document_version_id: None,
            actor: None,
            on_behalf_of: None,
            editors: vec![DocumentSyncEditor {
                agent_correlation_id: Some(Uuid::nil()),
                actor: Actor::new_from_user(user("macro|editor@example.com")),
                on_behalf_of: None,
            }],
        });
        let public = super::access::public(&snapshot);
        assert_eq!(public.name, "document.content_changed");
        assert_eq!(public.audience, document_audience());
        assert_eq!(
            serde_json::to_value(public.payload.as_ref()).unwrap(),
            json!({
                "event_type": "document.content_changed",
                "metadata": {
                    "document_id": DOCUMENT_ID,
                    "document_version_id": null,
                    "editors": [{"actor": "macro|editor@example.com", "on_behalf_of": null}],
                },
            })
        );
    }

    #[test]
    fn a_legacy_sync_actor_is_its_editor() {
        let snapshot = DocumentTopicEvent::SyncContentUpdated(DocumentSyncContentUpdatedMetadata {
            document_id: DOCUMENT_ID.to_owned(),
            file_type: FileType::Md,
            document_version_id: None,
            actor: Some(Actor::new_from_user(user("macro|editor@example.com"))),
            on_behalf_of: None,
            editors: Vec::new(),
        });
        let public = public(&snapshot);
        let DocumentPublicEvent::Change(DocumentChangePublicEvent::ContentChanged(change)) =
            public.payload.as_ref()
        else {
            panic!("a sync snapshot is a content change");
        };
        assert_eq!(change.editors.len(), 1);
    }

    #[test]
    fn appearance_only_updates_are_a_preview_appearance_change() {
        let event = appearance_update();
        let public = public(&event);
        assert_eq!(public.name, "document.appearance_changed");
        assert_eq!(public.stage, Stage::Preview);
        assert_eq!(public.audience, document_audience());
        assert_eq!(
            serde_json::to_value(public.payload.as_ref()).unwrap(),
            json!({
                "event_type": "document.appearance_changed",
                "metadata": {
                    "document_id": DOCUMENT_ID,
                    "actor": "macro|editor@example.com",
                    "on_behalf_of": null,
                },
            })
        );
    }

    #[test]
    fn lifecycle_events_stay_stable_and_unchanged() {
        let event = DocumentTopicEvent::Copied(DocumentCopiedMetadata {
            document_id: DOCUMENT_ID.to_owned(),
            source_document_id: DOCUMENT_ID.to_owned(),
            source_version_id: None,
            owner: owner(),
            actor: None,
            on_behalf_of: None,
            document_name: "Copy".to_owned(),
            file_type: None,
            project_id: None,
            sub_type: None,
        });
        let public = public(&event);
        assert_eq!(public.stage, Stage::Stable);
        assert_eq!(
            serde_json::to_value(public.payload.as_ref()).unwrap(),
            serde_json::to_value(&event).unwrap()
        );
    }

    #[test]
    fn purge_and_attachment_release_stay_internal() {
        let event = DocumentTopicEvent::Purged(DocumentPurgedMetadata {
            document_id: DOCUMENT_ID.to_owned(),
        });
        assert!(matches!(event.access().unwrap(), Access::Internal { .. }));
        let event = DocumentTopicEvent::EmailAttachmentsReleased(
            crate::events::EmailAttachmentsReleasedMetadata {
                trashed_document_ids: vec![DOCUMENT_ID.to_owned()],
                kept_document_ids: Vec::new(),
            },
        );
        assert!(matches!(event.access().unwrap(), Access::Internal { .. }));
    }

    /// Who a sharing change left out is routing for realtime removals: the
    /// public body is the one delivered before the field existed.
    #[test]
    fn an_unsharing_update_does_not_name_who_lost_access() {
        let base = match appearance_update() {
            DocumentTopicEvent::Updated(metadata) => metadata,
            _ => unreachable!(),
        };
        let event = DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
            appearance_change: None,
            share_permission_updated: true,
            lost_access: vec![user("macro|former@example.com")],
            ..base.clone()
        });
        let without = DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
            appearance_change: None,
            share_permission_updated: true,
            ..base
        });
        let public = public(&event);
        assert_eq!(public.name, "document.updated");
        let body = serde_json::to_value(public.payload.as_ref()).unwrap();
        assert!(body["metadata"].get("lost_access").is_none());
        assert_eq!(body["metadata"]["share_permission_updated"], true);
        assert_eq!(
            serde_json::to_string(public.payload.as_ref()).unwrap(),
            serde_json::to_string(&without).unwrap()
        );
    }

    /// A delivered lifecycle event's public body is the broker body, byte
    /// for byte, under the same audience.
    #[test]
    fn a_plain_update_keeps_its_exact_body() {
        let event = DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
            appearance_change: None,
            ..match appearance_update() {
                DocumentTopicEvent::Updated(metadata) => metadata,
                _ => unreachable!(),
            }
        });
        let public = public(&event);
        assert_eq!(public.name, "document.updated");
        assert_eq!(public.stage, Stage::Stable);
        assert_eq!(public.audience, document_audience());
        assert_eq!(
            serde_json::to_string(public.payload.as_ref()).unwrap(),
            serde_json::to_string(&event).unwrap()
        );
    }
}
