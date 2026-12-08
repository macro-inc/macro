mod agent_session_events;
mod channel_events;
mod folder_events;
mod pull_requests;

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use messages_core::models::SimpleMention;
use model_owner::Owner;
use time_tracking_core::events::TimeEntryChange;
use time_tracking_core::models::TimeEntrySource;
use uuid::Uuid;
use {
    ai_chat_core::events::ChatMessageDeletedMetadata, ai_chat_core::events::ChatMessageRole,
    ai_chat_core::events::ChatMessageSentMetadata, ai_chat_core::events::ChatTopicEvent,
    ai_chat_core::events::ChatUpdatedMetadata,
};
use {
    call_core::events::CallListViewersUpdatedMetadata,
    call_core::events::CallRecordImportedMetadata, call_core::events::CallRecordSummarizedMetadata,
    call_core::events::CallRecordingReadyMetadata,
};
use {
    channels_core::broker_events::ChannelDeletedMetadata,
    channels_core::broker_events::ChannelParticipantRemovedMetadata,
    channels_core::broker_events::ChannelUpdatedMetadata,
};
use {channels_core::models::ChannelSender, channels_core::models::ChannelType};
use {
    documents_core::events::DocumentContentUploadedMetadata,
    documents_core::events::DocumentCreatedMetadata,
    documents_core::events::DocumentDeletedMetadata,
    documents_core::events::DocumentInteractionMetadata,
    documents_core::events::DocumentPurgedMetadata,
    documents_core::events::DocumentSyncContentUpdatedMetadata,
    documents_core::events::DocumentUpdatedMetadata,
    documents_core::events::EmailAttachmentsReleasedMetadata,
    documents_core::events::InteractionReason,
};
use {
    email_core::events::EmailEventOrigin, email_core::events::EmailTopicEvent,
    email_core::events::MessageDraftSyncedMetadata, email_core::events::ThreadBackfilledMetadata,
    email_core::events::ThreadReadMetadata, email_core::events::ThreadSpamChangedMetadata,
    email_core::events::ThreadTrashedMetadata, email_core::events::ThreadsReindexReason,
    email_core::events::ThreadsReindexRequestedMetadata,
};
use {folder_core::events::ProjectDeletedMetadata, folder_core::events::ProjectTopicEvent};
use {
    macro_event_broker_core::Event, macro_event_broker_core::EventBrokerError,
    macro_event_broker_core::MacroEventCollection as _, macro_event_broker_core::MessageParts,
};
use {
    messages_core::events::MessageAttachmentCreatedMetadata,
    messages_core::events::MessageDeletedMetadata, messages_core::events::MessageEventAttachment,
    messages_core::events::MessagePostedMetadata,
};
use {
    properties_core::events::EntityPropertiesClearedMetadata,
    properties_core::events::EntityPropertyDeletedMetadata,
    properties_core::events::EntityPropertyUpdatedMetadata,
};

use super::*;
use soup_realtime_core::models::Delivery;

struct TestMessage {
    payload: Vec<u8>,
}

impl MessageParts for TestMessage {
    fn key(&self) -> Option<&str> {
        Some(DOCUMENT_ID)
    }

    fn payload(&self) -> Option<&[u8]> {
        Some(&self.payload)
    }

    fn topic(&self) -> &str {
        "macro.documents"
    }
}

fn decode_payload(payload: Vec<u8>) -> Result<DeclaredMacroEvent, EventBrokerError> {
    DeclaredMacroEvent::decode(&TestMessage { payload })
}

const DOCUMENT_ID: &str = "00000000-0000-0000-0000-000000000001";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|owner@example.com".to_string()).expect("valid user id")
}

fn updated_event() -> Event<DocumentTopicEvent> {
    Event::new(DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
        is_task: None,
        appearance_change: None,
        document_id: DOCUMENT_ID.to_string(),
        owner: Owner::User(user()),
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        document_name: Some("Updated".to_string()),
        previous_project_id: None,
        project_id: None,
        file_type: None,
        share_permission_updated: false,
        lost_access: Vec::new(),
    }))
}

fn access_source(patch: &SoupRealtimePatch) -> &Entity<'static> {
    patch
        .access_source
        .as_ref()
        .expect("patch has an access source")
}

fn patch_entity(patch: &SoupRealtimePatch) -> &Entity<'static> {
    patch.patch.value()
}

#[derive(Clone)]
struct FlakyService {
    attempts: Arc<AtomicUsize>,
    failures: HashSet<usize>,
    patches: Arc<Mutex<Vec<SoupRealtimePatch>>>,
}

impl SoupRealtimeService for FlakyService {
    async fn notify_users(&self, patches: Vec<SoupRealtimePatch>) -> Result<Delivery, Report> {
        self.patches.lock().expect("patches lock").extend(patches);
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
        if self.failures.contains(&attempt) {
            Err(rootcause::report!("temporary fan-out failure"))
        } else {
            Ok(Delivery::default())
        }
    }
}

fn flaky_service(failures: usize) -> FlakyService {
    FlakyService {
        attempts: Arc::new(AtomicUsize::new(0)),
        failures: (1..=failures).collect(),
        patches: Arc::new(Mutex::new(Vec::new())),
    }
}

#[tokio::test(start_paused = true)]
async fn neighbor_deadline_publishes_direct_patch_without_retrying() {
    struct PendingNeighbors(AtomicUsize);

    impl TaskDependencyNeighbors for PendingNeighbors {
        async fn neighbors(&self, _: &[Uuid], _: bool) -> Result<Vec<Entity<'static>>, Report> {
            self.0.fetch_add(1, Ordering::SeqCst);
            std::future::pending().await
        }
    }

    let neighbors = PendingNeighbors(AtomicUsize::new(0));
    let event = DeclaredMacroEvent::DocumentMacroEvent(DocumentMacroEvent::updated(
        DOCUMENT_ID,
        match updated_event().event {
            DocumentTopicEvent::Updated(metadata) => metadata,
            _ => unreachable!(),
        },
    ));
    let service = flaky_service(0);
    let commits = AtomicUsize::new(0);
    let started = tokio::time::Instant::now();
    let outcome = process_event(&service, &NoPullRequestSessions, &neighbors, &event, || {
        commits.fetch_add(1, Ordering::SeqCst);
    })
    .await;

    assert!(matches!(outcome, EventOutcome::Notified));
    assert_eq!(started.elapsed(), Duration::from_millis(250));
    assert_eq!(neighbors.0.load(Ordering::SeqCst), 1);
    assert_eq!(commits.load(Ordering::SeqCst), 1);
    assert_eq!(
        *service.patches.lock().expect("patches lock"),
        vec![update(EntityType::Document, DOCUMENT_ID)]
    );
}

#[test]
fn subscribes_to_all_existing_soup_source_topics() {
    assert_eq!(
        DeclaredMacroEvent::topics(),
        [
            "macro.github_pull_requests",
            "macro.documents",
            "macro.projects",
            "macro.chats",
            "macro.email",
            "macro.channels",
            "macro.messages",
            "macro.properties",
            "macro.initiatives",
            "macro.calls",
            "macro.time_entries",
            "macro.agent_session_lifecycle",
        ]
    );
}

fn time_entry_change() -> TimeEntryChange {
    TimeEntryChange {
        entry_id: Uuid::now_v7(),
        task_id: DOCUMENT_ID.to_string(),
        user_id: user(),
        minutes: 45,
        entry_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 20).expect("valid date"),
        source: TimeEntrySource::Manual,
        total_minutes: 120,
    }
}

#[test]
fn every_time_entry_event_refreshes_its_task() {
    for event in [
        TimeEntryTopicEvent::Logged(time_entry_change()),
        TimeEntryTopicEvent::Updated(time_entry_change()),
        TimeEntryTopicEvent::Deleted(time_entry_change()),
    ] {
        let patches = patches_from_time_entry_event(&event);
        assert_eq!(patches.len(), 1, "{event:?}");
        assert!(matches!(patches[0].patch, Patch::Updated(_)));
        assert_eq!(patch_entity(&patches[0]).entity_type, EntityType::Document);
        assert_eq!(patch_entity(&patches[0]).entity_id, DOCUMENT_ID);
        assert_eq!(access_source(&patches[0]), patch_entity(&patches[0]));
    }
}

#[tokio::test]
async fn logged_time_reaches_the_task_viewers_and_commits() {
    let event =
        DeclaredMacroEvent::TimeEntryMacroEvent(TimeEntryMacroEvent::logged(time_entry_change()));
    let service = flaky_service(0);
    let commits = AtomicUsize::new(0);

    assert!(matches!(
        process_event(
            &service,
            &NoPullRequestSessions,
            &NoNeighbors,
            &event,
            || {
                commits.fetch_add(1, Ordering::SeqCst);
            }
        )
        .await,
        EventOutcome::Notified
    ));
    assert_eq!(commits.load(Ordering::SeqCst), 1);
    let patches = service.patches.lock().expect("patches lock");
    assert_eq!(patches.len(), 1);
    assert_eq!(patch_entity(&patches[0]).entity_id, DOCUMENT_ID);
}

#[test]
fn document_lifecycle_events_map_to_updated_and_deleted_patches() {
    let created = DocumentTopicEvent::Created(DocumentCreatedMetadata {
        document_id: DOCUMENT_ID.to_string(),
        owner: Owner::User(user()),
        actor: None,
        on_behalf_of: None,
        document_name: "Created".to_string(),
        file_type: None,
        project_id: None,
        sub_type: None,
        created_at: None,
    });
    let deleted = DocumentTopicEvent::Deleted(DocumentDeletedMetadata {
        sub_type: None,
        document_id: DOCUMENT_ID.to_string(),
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        project_id: None,
    });

    let created = patches_from_document_event(&created);
    assert!(matches!(created[0].patch, Patch::Updated(_)));
    assert_eq!(patch_entity(&created[0]).entity_type, EntityType::Document);

    let deleted = patches_from_document_event(&deleted);
    assert!(matches!(deleted[0].patch, Patch::Deleted(_)));
    assert_eq!(patch_entity(&deleted[0]).entity_id, DOCUMENT_ID);
}

#[test]
fn released_email_attachments_leave_open_lists_only_when_trashed() {
    let second = Uuid::now_v7().to_string();
    let event = DocumentTopicEvent::EmailAttachmentsReleased(EmailAttachmentsReleasedMetadata {
        trashed_document_ids: vec![DOCUMENT_ID.to_string(), second.clone()],
        kept_document_ids: vec![Uuid::now_v7().to_string()],
    });

    let patches = patches_from_document_event(&event);

    assert_eq!(patches.len(), 2);
    assert!(
        patches
            .iter()
            .all(|patch| matches!(patch.patch, Patch::Deleted(_)))
    );
    assert_eq!(
        patches
            .iter()
            .map(|patch| patch_entity(patch).entity_id.clone())
            .collect::<Vec<_>>(),
        vec![DOCUMENT_ID.to_string(), second]
    );
}

#[test]
fn moving_a_document_out_of_a_project_updates_the_previous_project() {
    let previous_project_id = Uuid::now_v7().to_string();
    let event = DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
        is_task: None,
        appearance_change: None,
        document_id: DOCUMENT_ID.to_string(),
        owner: Owner::User(user()),
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        document_name: None,
        previous_project_id: Some(previous_project_id.clone()),
        project_id: None,
        file_type: None,
        share_permission_updated: false,
        lost_access: Vec::new(),
    });

    let patches = patches_from_document_event(&event);
    assert_eq!(patches.len(), 2);
    assert!(matches!(patches[1].patch, Patch::Updated(_)));
    assert_eq!(patch_entity(&patches[1]).entity_type, EntityType::Project);
    assert_eq!(patch_entity(&patches[1]).entity_id, previous_project_id);
}

#[test]
fn unsharing_a_document_removes_it_for_the_viewers_left_out() {
    let left_out = vec![
        MacroUserIdStr::try_from("macro|viewer@example.com".to_string()).expect("valid user id"),
    ];
    let event = DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
        is_task: None,
        appearance_change: None,
        document_id: DOCUMENT_ID.to_string(),
        owner: Owner::User(user()),
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        document_name: None,
        previous_project_id: None,
        project_id: None,
        file_type: None,
        share_permission_updated: true,
        lost_access: left_out.clone(),
    });

    let document = EntityType::Document.with_entity_string(DOCUMENT_ID.to_string());
    assert_eq!(
        patches_from_document_event(&event),
        vec![
            SoupRealtimePatch::for_entity(Patch::Updated(document.clone())),
            SoupRealtimePatch::only_for_former_accessors(Patch::Deleted(document), left_out),
        ]
    );
}

#[test]
fn a_document_update_from_before_lost_access_existed_names_no_one() {
    let mut encoded = serde_json::to_value(DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
        is_task: None,
        appearance_change: None,
        document_id: DOCUMENT_ID.to_string(),
        owner: Owner::User(user()),
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        document_name: None,
        previous_project_id: None,
        project_id: None,
        file_type: None,
        share_permission_updated: true,
        lost_access: Vec::new(),
    }))
    .unwrap();
    assert!(
        encoded["metadata"].get("lost_access").is_none(),
        "empty is omitted"
    );
    encoded["metadata"]
        .as_object_mut()
        .unwrap()
        .remove("lost_access");
    let event: DocumentTopicEvent = serde_json::from_value(encoded).unwrap();
    assert_eq!(patches_from_document_event(&event).len(), 1);
}

#[test]
fn document_edit_interactions_map_to_updated_patches() {
    let edited = DocumentTopicEvent::Interaction(DocumentInteractionMetadata {
        document_id: DOCUMENT_ID.to_string(),
        reason: InteractionReason::Edited,
    });
    let first_join = DocumentTopicEvent::Interaction(DocumentInteractionMetadata {
        document_id: DOCUMENT_ID.to_string(),
        reason: InteractionReason::FirstJoin,
    });

    assert!(matches!(
        patches_from_document_event(&edited)[0].patch,
        Patch::Updated(_)
    ));
    assert!(patches_from_document_event(&first_join).is_empty());
}

#[test]
fn search_only_document_events_do_not_emit_patches() {
    let events = [
        DocumentTopicEvent::ContentUploaded(DocumentContentUploadedMetadata {
            document_id: DOCUMENT_ID.to_string(),
            owner: Owner::User(user()),
            file_type: "pdf".parse().expect("valid file type"),
            document_version_id: Some("convert".to_string()),
        }),
        DocumentTopicEvent::SyncContentUpdated(DocumentSyncContentUpdatedMetadata {
            editors: Vec::new(),
            document_id: DOCUMENT_ID.to_string(),
            file_type: "md".parse().expect("valid file type"),
            document_version_id: None,
            actor: None,
            on_behalf_of: None,
        }),
        DocumentTopicEvent::Purged(DocumentPurgedMetadata {
            document_id: DOCUMENT_ID.to_string(),
        }),
    ];

    for event in events {
        assert!(patches_from_document_event(&event).is_empty());
    }
}

#[test]
fn project_deletion_maps_cascade_entities_to_deleted_patches() {
    let project_id = Uuid::now_v7().to_string();
    let child_id = Uuid::now_v7().to_string();
    let document_id = Uuid::now_v7().to_string();
    let chat_id = Uuid::now_v7().to_string();
    let event = ProjectTopicEvent::Deleted(ProjectDeletedMetadata {
        project_id: project_id.clone(),
        owner: Owner::User(user()),
        actor_user_id: None,
        parent_project_id: None,
        deleted_project_ids: vec![project_id.clone(), child_id.clone()],
        deleted_document_ids: vec![document_id.clone()],
        deleted_chat_ids: vec![chat_id.clone()],
    });

    let patches = patches_from_project_event(&event);
    assert_eq!(patches.len(), 4);
    assert!(
        patches
            .iter()
            .all(|patch| matches!(patch.patch, Patch::Deleted(_)))
    );
    let entities = patches
        .iter()
        .map(patch_entity)
        .map(|entity| (entity.entity_type, entity.entity_id.as_ref()))
        .collect::<Vec<_>>();
    assert!(entities.contains(&(EntityType::Project, project_id.as_str())));
    assert!(entities.contains(&(EntityType::Project, child_id.as_str())));
    assert!(entities.contains(&(EntityType::Document, document_id.as_str())));
    assert!(entities.contains(&(EntityType::Chat, chat_id.as_str())));
}

#[test]
fn chat_metadata_events_map_to_updated_patches() {
    let event = ChatTopicEvent::Updated(ChatUpdatedMetadata {
        chat_id: DOCUMENT_ID.to_string(),
        actor_user_id: user(),
        name: Some("Renamed".to_string()),
        previous_project_id: None,
        project_id: None,
        share_permission_updated: false,
    });

    let patches = patches_from_chat_event(&event);
    assert_eq!(patches.len(), 1);
    assert!(matches!(patches[0].patch, Patch::Updated(_)));
    assert_eq!(patch_entity(&patches[0]).entity_type, EntityType::Chat);
}

#[test]
fn moving_a_chat_out_of_a_project_updates_the_previous_project() {
    let previous_project_id = Uuid::now_v7().to_string();
    let event = ChatTopicEvent::Updated(ChatUpdatedMetadata {
        chat_id: DOCUMENT_ID.to_string(),
        actor_user_id: user(),
        name: None,
        previous_project_id: Some(previous_project_id.clone()),
        project_id: None,
        share_permission_updated: false,
    });

    let patches = patches_from_chat_event(&event);
    assert_eq!(patches.len(), 2);
    assert!(matches!(patches[1].patch, Patch::Updated(_)));
    assert_eq!(patch_entity(&patches[1]).entity_type, EntityType::Project);
    assert_eq!(patch_entity(&patches[1]).entity_id, previous_project_id);
}

#[test]
fn deleted_chat_messages_do_not_change_soup() {
    let event = ChatTopicEvent::MessageDeleted(ChatMessageDeletedMetadata {
        chat_id: DOCUMENT_ID.to_string(),
        message_id: Uuid::now_v7().to_string(),
    });

    assert!(patches_from_chat_event(&event).is_empty());
}

#[test]
fn sent_chat_messages_refresh_the_soup_model() {
    for role in [ChatMessageRole::User, ChatMessageRole::Assistant] {
        let event = ChatTopicEvent::MessageSent(ChatMessageSentMetadata {
            chat_id: DOCUMENT_ID.to_string(),
            message_id: Uuid::now_v7().to_string(),
            role,
            model: "openai/gpt-5.6".to_string(),
            actor_user_id: None,
            attachment_count: 0,
        });
        let patches = patches_from_chat_event(&event);
        assert_eq!(patches.len(), 1);
        assert!(matches!(patches[0].patch, Patch::Updated(_)));
        assert_eq!(patch_entity(&patches[0]).entity_type, EntityType::Chat);
        assert_eq!(patch_entity(&patches[0]).entity_id, DOCUMENT_ID);
    }
}

#[test]
fn task_property_updates_map_to_document_updates() {
    let event = PropertyTopicEvent::EntityPropertyUpdated(EntityPropertyUpdatedMetadata {
        inherited_from_project: None,
        entity_property_id: Uuid::now_v7(),
        entity_id: DOCUMENT_ID.to_string(),
        entity_type: PropertyEntityType::Task,
        property_definition_id: Uuid::now_v7(),
        actor_user_id: Some(user()),
        actor: None,
        on_behalf_of: None,
        source: None,
        value: None,
        previous_value: None,
        updated_at: Utc::now(),
    });

    let patches = patches_from_property_event(&event);
    assert_eq!(patches.len(), 1);
    assert!(matches!(patches[0].patch, Patch::Updated(_)));
    assert_eq!(patch_entity(&patches[0]).entity_type, EntityType::Document);
    assert_eq!(patch_entity(&patches[0]).entity_id, DOCUMENT_ID);
}

#[test]
fn crm_contact_property_updates_map_to_contact_updates() {
    let contact_id = Uuid::now_v7().to_string();
    let event = PropertyTopicEvent::EntityPropertyUpdated(EntityPropertyUpdatedMetadata {
        inherited_from_project: None,
        entity_property_id: Uuid::now_v7(),
        entity_id: contact_id.clone(),
        entity_type: PropertyEntityType::Contact,
        property_definition_id: Uuid::now_v7(),
        actor_user_id: Some(user()),
        actor: None,
        on_behalf_of: None,
        source: None,
        value: None,
        previous_value: None,
        updated_at: Utc::now(),
    });

    let patches = patches_from_property_event(&event);
    assert_eq!(patches.len(), 1);
    assert!(matches!(patches[0].patch, Patch::Updated(_)));
    assert_eq!(
        patch_entity(&patches[0]).entity_type,
        EntityType::CrmContact
    );
    assert_eq!(patch_entity(&patches[0]).entity_id, contact_id);
}

#[test]
fn deleting_or_clearing_properties_updates_the_soup_entity() {
    let thread_id = Uuid::now_v7().to_string();
    let deleted = PropertyTopicEvent::EntityPropertyDeleted(EntityPropertyDeletedMetadata {
        entity_property_id: Uuid::now_v7(),
        entity_id: thread_id.clone(),
        entity_type: PropertyEntityType::Thread,
        property_definition_id: Uuid::now_v7(),
        actor_user_id: Some(user()),
        actor: None,
        on_behalf_of: None,
    });
    let company_id = Uuid::now_v7().to_string();
    let cleared = PropertyTopicEvent::EntityPropertiesCleared(EntityPropertiesClearedMetadata {
        entity_id: company_id.clone(),
        entity_type: PropertyEntityType::Company,
        actor_user_id: Some(user()),
        actor: None,
        on_behalf_of: None,
    });

    let deleted = patches_from_property_event(&deleted);
    assert!(matches!(deleted[0].patch, Patch::Updated(_)));
    assert_eq!(
        patch_entity(&deleted[0]).entity_type,
        EntityType::EmailThread
    );
    assert_eq!(patch_entity(&deleted[0]).entity_id, thread_id);

    let cleared = patches_from_property_event(&cleared);
    assert!(matches!(cleared[0].patch, Patch::Updated(_)));
    assert_eq!(
        patch_entity(&cleared[0]).entity_type,
        EntityType::CrmCompany
    );
    assert_eq!(patch_entity(&cleared[0]).entity_id, company_id);
}

#[test]
fn initiative_purge_cleanup_cannot_replace_the_deletion_in_either_event_order() {
    let id = Uuid::now_v7();
    let purged = InitiativeTopicEvent::Purged {
        initiative_id: project_core::models::InitiativeId::from_uuid(id),
        audience_user_ids: Vec::new(),
        folder_id: None,
        parent_folder_id: None,
    };
    let cleanup = PropertyTopicEvent::EntityPropertiesCleared(EntityPropertiesClearedMetadata {
        entity_id: id.to_string(),
        entity_type: PropertyEntityType::Initiative,
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
    });

    for cleanup_first in [false, true] {
        let deletion = patches_from_initiative_event(&purged);
        let cleanup = patches_from_property_event(&cleanup);
        let patches = if cleanup_first {
            [cleanup, deletion].concat()
        } else {
            [deletion, cleanup].concat()
        };
        assert_eq!(patches.len(), 1);
        assert!(matches!(patches[0].patch, Patch::Deleted(_)));
        assert_eq!(
            patch_entity(&patches[0]).entity_type,
            EntityType::Initiative
        );
        assert_eq!(patch_entity(&patches[0]).entity_id, id.to_string());
    }
}

#[test]
fn attributed_initiative_clears_and_other_system_clears_still_refresh_soup() {
    let metadata = EntityPropertiesClearedMetadata {
        entity_id: Uuid::now_v7().to_string(),
        entity_type: PropertyEntityType::Initiative,
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
    };
    for metadata in [
        EntityPropertiesClearedMetadata {
            actor_user_id: Some(user()),
            ..metadata.clone()
        },
        EntityPropertiesClearedMetadata {
            actor: Some(ChannelSender::new_from_user(user())),
            ..metadata.clone()
        },
        EntityPropertiesClearedMetadata {
            on_behalf_of: Some(user()),
            ..metadata.clone()
        },
        EntityPropertiesClearedMetadata {
            entity_type: PropertyEntityType::Company,
            ..metadata
        },
    ] {
        let entity_id = metadata.entity_id.clone();
        let patches =
            patches_from_property_event(&PropertyTopicEvent::EntityPropertiesCleared(metadata));
        assert_eq!(patches.len(), 1);
        assert!(matches!(patches[0].patch, Patch::Updated(_)));
        assert_eq!(patch_entity(&patches[0]).entity_id, entity_id);
    }
}

#[test]
fn a_cell_edit_updates_the_database_row() {
    let row = "70000000-0000-0000-0000-000000000001";
    let event = PropertyTopicEvent::EntityPropertyUpdated(EntityPropertyUpdatedMetadata {
        inherited_from_project: None,
        entity_property_id: Uuid::from_u128(0xe0000000_0000_0000_0000_000000000001),
        entity_id: row.to_string(),
        entity_type: PropertyEntityType::DatabaseRow,
        property_definition_id: Uuid::from_u128(0x5e1ec700_0000_0000_0000_000000000001),
        actor_user_id: Some(user()),
        actor: None,
        on_behalf_of: None,
        source: None,
        value: None,
        previous_value: None,
        updated_at: Utc::now(),
    });

    let patches = patches_from_property_event(&event);

    assert_eq!(patches.len(), 1);
    assert!(matches!(patches[0].patch, Patch::Updated(_)));
    assert_eq!(
        patch_entity(&patches[0]).entity_type,
        EntityType::DatabaseRow
    );
    assert_eq!(patch_entity(&patches[0]).entity_id, row);
    assert_eq!(
        access_source(&patches[0]).entity_type,
        EntityType::DatabaseRow
    );
}

#[test]
fn property_events_for_non_property_soup_items_are_ignored() {
    for entity_type in [PropertyEntityType::Channel, PropertyEntityType::User] {
        let event = PropertyTopicEvent::EntityPropertiesCleared(EntityPropertiesClearedMetadata {
            entity_id: DOCUMENT_ID.to_string(),
            entity_type,
            actor_user_id: Some(user()),
            actor: None,
            on_behalf_of: None,
        });
        assert!(patches_from_property_event(&event).is_empty());
    }
}

#[test]
fn email_state_events_map_to_updated_or_deleted_patches() {
    let thread_id = Uuid::now_v7();
    let read = EmailTopicEvent::ThreadRead(ThreadReadMetadata {
        link_id: Uuid::now_v7(),
        owner: user(),
        actor: Some(user()),
        thread_id,
        is_read: true,
        origin: EmailEventOrigin::UserAction,
    });
    let trashed = EmailTopicEvent::ThreadTrashed(ThreadTrashedMetadata {
        link_id: Uuid::now_v7(),
        owner: user(),
        actor: Some(user()),
        thread_id,
        trashed: true,
        origin: EmailEventOrigin::UserAction,
    });

    assert!(matches!(
        patches_from_email_event(&read)[0].patch,
        Patch::Updated(_)
    ));
    assert!(matches!(
        patches_from_email_event(&trashed)[0].patch,
        Patch::Deleted(_)
    ));
}

#[test]
fn new_email_events_map_to_realtime_thread_patches() {
    let link_id = Uuid::now_v7();
    let thread_id = Uuid::now_v7();
    let second_thread_id = Uuid::now_v7();

    let visible_draft = EmailTopicEvent::MessageDraftSynced(MessageDraftSyncedMetadata {
        link_id,
        owner: user(),
        message_id: Uuid::now_v7(),
        provider_message_id: "message-id".to_string(),
        thread_id,
        provider_thread_id: "thread-id".to_string(),
        is_spam_or_trash: false,
    });
    let hidden_draft = EmailTopicEvent::MessageDraftSynced(MessageDraftSyncedMetadata {
        link_id,
        owner: user(),
        message_id: Uuid::now_v7(),
        provider_message_id: "hidden-message-id".to_string(),
        thread_id,
        provider_thread_id: "thread-id".to_string(),
        is_spam_or_trash: true,
    });
    let marked_spam = EmailTopicEvent::ThreadSpamChanged(ThreadSpamChangedMetadata {
        link_id,
        owner: user(),
        actor: Some(user()),
        thread_id,
        spam: true,
        origin: EmailEventOrigin::UserAction,
    });
    let restored_from_spam = EmailTopicEvent::ThreadSpamChanged(ThreadSpamChangedMetadata {
        link_id,
        owner: user(),
        actor: Some(user()),
        thread_id,
        spam: false,
        origin: EmailEventOrigin::UserAction,
    });
    let backfilled = EmailTopicEvent::ThreadBackfilled(ThreadBackfilledMetadata {
        link_id,
        owner: user(),
        thread_id,
    });
    let reindex_requested =
        EmailTopicEvent::ThreadsReindexRequested(ThreadsReindexRequestedMetadata {
            link_id,
            owner: user(),
            thread_ids: vec![thread_id, second_thread_id],
            reason: ThreadsReindexReason::ContactsChanged,
        });

    assert!(matches!(
        patches_from_email_event(&visible_draft)[0].patch,
        Patch::Updated(_)
    ));
    assert!(patches_from_email_event(&hidden_draft).is_empty());
    assert!(matches!(
        patches_from_email_event(&marked_spam)[0].patch,
        Patch::Deleted(_)
    ));
    assert!(matches!(
        patches_from_email_event(&restored_from_spam)[0].patch,
        Patch::Updated(_)
    ));
    assert!(matches!(
        patches_from_email_event(&backfilled)[0].patch,
        Patch::Updated(_)
    ));

    let reindex_patches = patches_from_email_event(&reindex_requested);
    assert_eq!(reindex_patches.len(), 2);
    assert_eq!(
        patch_entity(&reindex_patches[0]).entity_id,
        thread_id.to_string()
    );
    assert_eq!(
        patch_entity(&reindex_patches[1]).entity_id,
        second_thread_id.to_string()
    );
}

fn posted(
    parent: MessageParent,
    message_id: Uuid,
    mentions: Vec<SimpleMention>,
) -> MessagePostedMetadata {
    MessagePostedMetadata {
        silent: false,
        parent,
        message_id,
        thread_id: None,
        root_id: message_id,
        sender: ChannelSender::new_from_user(user()),
        triggered_by: None,
        content: "shared".to_string(),
        mentions,
        attachments: Vec::new(),
        created_at: Utc::now(),
    }
}

#[test]
fn deleting_a_channel_reaches_the_members_it_had() {
    let channel_id = Uuid::now_v7();
    let members = vec![
        user(),
        MacroUserIdStr::try_from("macro|member@example.com".to_string()).expect("valid user id"),
    ];
    let event = ChannelTopicEvent::Deleted(ChannelDeletedMetadata {
        channel_id,
        actor: ChannelSender::new_from_user(user()),
        participant_user_ids: members.clone(),
    });

    let patches = patches_from_channel_event(&event);

    assert_eq!(
        patches,
        vec![
            SoupRealtimePatch::for_entity(Patch::Deleted(
                EntityType::Channel.with_entity_string(channel_id.to_string())
            ))
            .with_named_recipients(members)
        ]
    );
}

#[test]
fn removed_participants_lose_a_private_channel_and_keep_a_team_or_public_one() {
    let channel_id = Uuid::now_v7();
    let channel = EntityType::Channel.with_entity_string(channel_id.to_string());
    let removed = vec![
        MacroUserIdStr::try_from("macro|member@example.com".to_string()).expect("valid user id"),
    ];
    for (channel_type, for_removed) in [
        (ChannelType::Private, Patch::Deleted(channel.clone())),
        (ChannelType::DirectMessage, Patch::Deleted(channel.clone())),
        (ChannelType::Team, Patch::Updated(channel.clone())),
        (ChannelType::Public, Patch::Updated(channel.clone())),
    ] {
        let event = ChannelTopicEvent::ParticipantRemoved(ChannelParticipantRemovedMetadata {
            channel_id,
            channel_type,
            removed_by: user(),
            removed_user_ids: removed.clone(),
        });

        let patches = patches_from_channel_event(&event);

        assert_eq!(
            patches,
            vec![
                SoupRealtimePatch::for_entity(Patch::Updated(channel.clone())),
                SoupRealtimePatch::only_for_former_accessors(for_removed, removed.clone()),
            ],
            "{channel_type:?}"
        );
    }
}

#[test]
fn every_channel_settings_update_refreshes_the_channel_for_its_members() {
    let channel_id = Uuid::now_v7();
    let event = ChannelTopicEvent::Updated(ChannelUpdatedMetadata {
        channel_id,
        actor: user(),
        previous_name: Some("Planning".to_string()),
        channel_name: Some("Planning".to_string()),
    });

    assert_eq!(
        patches_from_channel_event(&event),
        vec![SoupRealtimePatch::for_entity(Patch::Updated(
            EntityType::Channel.with_entity_string(channel_id.to_string())
        ))]
    );
}

#[test]
fn attachment_events_update_referenced_documents_for_channel_members() {
    let channel_id = Uuid::now_v7();
    let message_id = Uuid::now_v7();
    let event = MessageTopicEvent::AttachmentCreated(MessageAttachmentCreatedMetadata {
        triggered_by: None,
        parent: MessageParent::Channel(channel_id),
        message_id,
        thread_id: None,
        root_id: message_id,
        actor: ChannelSender::new_from_user(user()),
        attachments: vec![MessageEventAttachment {
            attachment_id: Uuid::now_v7(),
            entity_type: "document".to_string(),
            entity_id: DOCUMENT_ID.to_string(),
            created_at: Utc::now(),
        }],
    });

    let patches = patches_from_message_event(&event);
    assert_eq!(patches.len(), 2);
    assert_eq!(patch_entity(&patches[0]).entity_type, EntityType::Channel);
    assert_eq!(patch_entity(&patches[0]).entity_id, channel_id.to_string());
    assert_eq!(patch_entity(&patches[1]).entity_type, EntityType::Document);
    assert_eq!(patch_entity(&patches[1]).entity_id, DOCUMENT_ID);
    assert_eq!(access_source(&patches[1]).entity_type, EntityType::Channel);
    assert_eq!(access_source(&patches[1]).entity_id, channel_id.to_string());
}

#[test]
fn posted_message_mentions_update_referenced_documents_for_channel_members() {
    let channel_id = Uuid::now_v7();
    let event = MessageTopicEvent::Posted(posted(
        MessageParent::Channel(channel_id),
        Uuid::now_v7(),
        vec![SimpleMention {
            entity_type: "document".to_string(),
            entity_id: DOCUMENT_ID.to_string(),
        }],
    ));

    let patches = patches_from_message_event(&event);
    assert_eq!(patches.len(), 3);
    assert_eq!(patch_entity(&patches[2]).entity_type, EntityType::Document);
    assert_eq!(patch_entity(&patches[2]).entity_id, DOCUMENT_ID);
    assert_eq!(access_source(&patches[2]).entity_type, EntityType::Channel);
    assert_eq!(access_source(&patches[2]).entity_id, channel_id.to_string());
}

#[test]
fn posted_message_mentions_update_referenced_agent_sessions_for_channel_members() {
    let channel_id = Uuid::now_v7();
    let session_id = Uuid::now_v7().to_string();
    let event = MessageTopicEvent::Posted(posted(
        MessageParent::Channel(channel_id),
        Uuid::now_v7(),
        vec![SimpleMention {
            entity_type: "agent_session".to_string(),
            entity_id: session_id.to_string(),
        }],
    ));

    let patches = patches_from_message_event(&event);
    assert_eq!(patches.len(), 3);
    assert_eq!(
        patch_entity(&patches[2]).entity_type,
        EntityType::AgentSession
    );
    assert_eq!(patch_entity(&patches[2]).entity_id, session_id);
    assert_eq!(access_source(&patches[2]).entity_type, EntityType::Channel);
    assert_eq!(access_source(&patches[2]).entity_id, channel_id.to_string());
}

#[test]
fn document_discussion_posts_patch_nothing() {
    let event = MessageTopicEvent::Posted(posted(
        MessageParent::parse("document", DOCUMENT_ID).unwrap(),
        Uuid::now_v7(),
        vec![],
    ));
    assert!(patches_from_message_event(&event).is_empty());
}

#[test]
fn deleting_a_root_channel_message_deletes_its_thread_patch() {
    let channel_id = Uuid::now_v7();
    let message_id = Uuid::now_v7();
    let event = MessageTopicEvent::Deleted(MessageDeletedMetadata {
        parent: MessageParent::Channel(channel_id),
        message_id,
        thread_id: None,
        root_id: message_id,
        actor: ChannelSender::new_from_user(user()),
        deleted_at: None,
    });

    let patches = patches_from_message_event(&event);
    assert_eq!(patches.len(), 2);
    assert!(matches!(patches[0].patch, Patch::Updated(_)));
    assert!(matches!(patches[1].patch, Patch::Deleted(_)));
    assert_eq!(patch_entity(&patches[1]).entity_id, message_id.to_string());
    assert_eq!(access_source(&patches[1]).entity_type, EntityType::Channel);
}

#[tokio::test]
async fn updated_payload_maps_to_document_patch_and_commits() {
    let event = DeclaredMacroEvent::DocumentMacroEvent(DocumentMacroEvent::with_event(
        DOCUMENT_ID,
        updated_event(),
    ));
    let service = flaky_service(0);
    let commits = AtomicUsize::new(0);

    assert!(matches!(
        process_event(
            &service,
            &NoPullRequestSessions,
            &NoNeighbors,
            &event,
            || {
                commits.fetch_add(1, Ordering::SeqCst);
            }
        )
        .await,
        EventOutcome::Notified
    ));
    assert_eq!(commits.load(Ordering::SeqCst), 1);

    let patches = service.patches.lock().expect("patches lock");
    assert_eq!(patches.len(), 1);
    assert!(matches!(patches[0].patch, Patch::Updated(_)));
    assert_eq!(patch_entity(&patches[0]).entity_id, DOCUMENT_ID);
}

#[test]
fn malformed_and_unknown_events_are_rejected_by_the_declared_collection() {
    assert!(decode_payload(b"not json".to_vec()).is_err());

    let unknown = serde_json::json!({
        "event_id": "00000000-0000-0000-0000-000000000003",
        "schema_version": 1,
        "event_type": "document.restored",
        "metadata": { "document_id": DOCUMENT_ID }
    });
    let payload = serde_json::to_vec(&unknown).expect("serializable JSON");
    assert!(decode_payload(payload).is_err());
}

#[tokio::test(start_paused = true)]
async fn transient_service_failures_are_retried_before_committing() {
    let event = DeclaredMacroEvent::DocumentMacroEvent(DocumentMacroEvent::with_event(
        DOCUMENT_ID,
        updated_event(),
    ));
    let service = flaky_service(MAX_NOTIFY_ATTEMPTS - 1);
    let commits = AtomicUsize::new(0);
    let started = tokio::time::Instant::now();

    let outcome = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &event,
        || {
            assert_eq!(service.attempts.load(Ordering::SeqCst), MAX_NOTIFY_ATTEMPTS);
            commits.fetch_add(1, Ordering::SeqCst);
        },
    )
    .await;

    assert!(matches!(outcome, EventOutcome::Notified));
    assert_eq!(commits.load(Ordering::SeqCst), 1);
    assert_eq!(started.elapsed(), Duration::from_secs(15));
}

#[tokio::test(start_paused = true)]
async fn exhausted_service_retries_drop_and_commit_the_event() {
    let event = DeclaredMacroEvent::DocumentMacroEvent(DocumentMacroEvent::with_event(
        DOCUMENT_ID,
        updated_event(),
    ));
    let service = flaky_service(MAX_NOTIFY_ATTEMPTS);
    let commits = AtomicUsize::new(0);
    let started = tokio::time::Instant::now();

    let outcome = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &event,
        || {
            assert_eq!(service.attempts.load(Ordering::SeqCst), MAX_NOTIFY_ATTEMPTS);
            assert_eq!(started.elapsed(), Duration::from_secs(15));
            commits.fetch_add(1, Ordering::SeqCst);
        },
    )
    .await;

    assert!(matches!(outcome, EventOutcome::Dropped));
    assert_eq!(commits.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn dropped_event_does_not_prevent_later_events_from_being_processed() {
    let first_event = reindex_event(vec![Uuid::now_v7()]);
    let next_event = reindex_event(vec![Uuid::now_v7()]);
    let service = flaky_service(MAX_NOTIFY_ATTEMPTS);
    let committed_offsets = Mutex::new(Vec::new());

    let first_outcome = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &first_event,
        || {
            assert_eq!(service.attempts.load(Ordering::SeqCst), MAX_NOTIFY_ATTEMPTS);
            committed_offsets.lock().expect("offsets lock").push(0);
        },
    )
    .await;
    assert!(matches!(first_outcome, EventOutcome::Dropped));

    let next_outcome = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &next_event,
        || {
            assert_eq!(
                service.attempts.load(Ordering::SeqCst),
                MAX_NOTIFY_ATTEMPTS + 1
            );
            committed_offsets.lock().expect("offsets lock").push(1);
        },
    )
    .await;
    assert!(matches!(next_outcome, EventOutcome::Notified));
    assert_eq!(*committed_offsets.lock().expect("offsets lock"), vec![0, 1]);
}

fn reindex_event(thread_ids: Vec<Uuid>) -> DeclaredMacroEvent {
    DeclaredMacroEvent::EmailMacroEvent(EmailMacroEvent::threads_reindex_requested(
        ThreadsReindexRequestedMetadata {
            link_id: Uuid::now_v7(),
            owner: user(),
            thread_ids,
            reason: ThreadsReindexReason::ContactsChanged,
        },
    ))
}

#[tokio::test(start_paused = true)]
async fn multi_batch_event_retries_only_the_failed_batch_before_committing() {
    let thread_ids: Vec<_> = (0..NOTIFY_BATCH_SIZE + 2).map(|_| Uuid::now_v7()).collect();
    let event = reindex_event(thread_ids.clone());
    let mut service = flaky_service(0);
    service.failures.insert(2);
    let commits = AtomicUsize::new(0);

    let outcome = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &event,
        || {
            assert_eq!(service.attempts.load(Ordering::SeqCst), 3);
            commits.fetch_add(1, Ordering::SeqCst);
        },
    )
    .await;

    assert!(matches!(outcome, EventOutcome::Notified));
    let patches = service.patches.lock().expect("patches lock");
    let attempts: Vec<_> = patches
        .iter()
        .map(|patch| patch_entity(patch).entity_id.to_string())
        .collect();
    let last_batch = &thread_ids[NOTIFY_BATCH_SIZE..];
    let expected: Vec<_> = thread_ids[..NOTIFY_BATCH_SIZE]
        .iter()
        .chain(last_batch)
        .chain(last_batch)
        .map(|id| id.to_string())
        .collect();
    assert_eq!(attempts, expected);
    assert_eq!(commits.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn partial_event_failure_discards_remaining_batches_and_commits() {
    let thread_ids: Vec<_> = (0..2 * NOTIFY_BATCH_SIZE + 1)
        .map(|_| Uuid::now_v7())
        .collect();
    let event = reindex_event(thread_ids.clone());
    let mut service = flaky_service(0);
    service.failures = (2..=MAX_NOTIFY_ATTEMPTS + 1).collect();
    let commits = AtomicUsize::new(0);

    let outcome = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &event,
        || {
            assert_eq!(
                service.attempts.load(Ordering::SeqCst),
                MAX_NOTIFY_ATTEMPTS + 1
            );
            commits.fetch_add(1, Ordering::SeqCst);
        },
    )
    .await;

    assert!(matches!(outcome, EventOutcome::Dropped));
    assert_eq!(commits.load(Ordering::SeqCst), 1);
    let patches = service.patches.lock().expect("patches lock");
    let attempted: HashSet<String> = patches
        .iter()
        .map(|patch| patch_entity(patch).entity_id.to_string())
        .collect();
    assert_eq!(patches.len(), NOTIFY_BATCH_SIZE * (1 + MAX_NOTIFY_ATTEMPTS));
    assert_eq!(attempted.len(), 2 * NOTIFY_BATCH_SIZE);
    assert!(!attempted.contains(&thread_ids[2 * NOTIFY_BATCH_SIZE].to_string()));
}

#[tokio::test]
async fn ignored_event_commits_without_notifying() {
    let event = reindex_event(Vec::new());
    let service = flaky_service(0);
    let commits = AtomicUsize::new(0);

    let outcome = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &event,
        || {
            commits.fetch_add(1, Ordering::SeqCst);
        },
    )
    .await;

    assert!(matches!(outcome, EventOutcome::Ignored));
    assert_eq!(service.attempts.load(Ordering::SeqCst), 0);
    assert_eq!(commits.load(Ordering::SeqCst), 1);
}

struct GatedService(tokio::sync::Semaphore);

impl SoupRealtimeService for GatedService {
    async fn notify_users(&self, _patches: Vec<SoupRealtimePatch>) -> Result<Delivery, Report> {
        self.0.acquire().await.expect("gate remains open").forget();
        Ok(Delivery::default())
    }
}

#[tokio::test]
async fn offset_is_committed_only_after_every_batch_finishes() {
    let event = reindex_event((0..NOTIFY_BATCH_SIZE + 1).map(|_| Uuid::now_v7()).collect());
    let service = GatedService(tokio::sync::Semaphore::new(0));
    let commits = AtomicUsize::new(0);
    let process = process_event(
        &service,
        &NoPullRequestSessions,
        &NoNeighbors,
        &event,
        || {
            commits.fetch_add(1, Ordering::SeqCst);
        },
    );
    tokio::pin!(process);

    assert!(futures::poll!(&mut process).is_pending());
    assert_eq!(commits.load(Ordering::SeqCst), 0);
    service.0.add_permits(1);
    assert!(futures::poll!(&mut process).is_pending());
    assert_eq!(commits.load(Ordering::SeqCst), 0);
    service.0.add_permits(1);
    assert!(matches!(process.await, EventOutcome::Notified));
    assert_eq!(commits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn cancellation_during_publication_leaves_the_event_uncommitted() {
    let event = reindex_event(vec![Uuid::now_v7()]);
    let service = GatedService(tokio::sync::Semaphore::new(0));
    let commits = AtomicUsize::new(0);
    {
        let process = process_event(
            &service,
            &NoPullRequestSessions,
            &NoNeighbors,
            &event,
            || {
                commits.fetch_add(1, Ordering::SeqCst);
            },
        );
        tokio::pin!(process);
        assert!(futures::poll!(&mut process).is_pending());
    }
    service.0.add_permits(1);
    assert_eq!(commits.load(Ordering::SeqCst), 0);
}

#[tokio::test(start_paused = true)]
async fn cancellation_during_retry_backoff_leaves_the_event_uncommitted() {
    let event = reindex_event(vec![Uuid::now_v7()]);
    let service = flaky_service(MAX_NOTIFY_ATTEMPTS);
    let commits = AtomicUsize::new(0);
    {
        let process = process_event(
            &service,
            &NoPullRequestSessions,
            &NoNeighbors,
            &event,
            || {
                commits.fetch_add(1, Ordering::SeqCst);
            },
        );
        tokio::pin!(process);
        assert!(futures::poll!(&mut process).is_pending());
        assert_eq!(service.attempts.load(Ordering::SeqCst), 1);
        assert_eq!(commits.load(Ordering::SeqCst), 0);
    }

    tokio::time::advance(Duration::from_secs(15)).await;
    assert_eq!(service.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(commits.load(Ordering::SeqCst), 0);
}

#[test]
fn initiative_lifecycle_and_properties_refresh_the_soup_entity() {
    use {project_core::events::InitiativeChange, project_core::models::InitiativeId};

    let id = InitiativeId::from_uuid(Uuid::from_u128(42));
    for event in [
        InitiativeTopicEvent::Created(InitiativeChange {
            initiative_id: id,
            attribution: None,
            occurred_at: Utc::now(),
            lost_access: Vec::new(),
            folder_id: None,
            parent_folder_id: None,
            previous_parent_folder_id: None,
        }),
        InitiativeTopicEvent::Updated(InitiativeChange {
            initiative_id: id,
            attribution: None,
            occurred_at: Utc::now(),
            lost_access: Vec::new(),
            folder_id: None,
            parent_folder_id: None,
            previous_parent_folder_id: None,
        }),
    ] {
        assert_eq!(
            patches_from_initiative_event(&event),
            vec![update(EntityType::Initiative, id)]
        );
    }
    assert_eq!(
        property_update(PropertyEntityType::Initiative, &id.to_string()),
        vec![update(EntityType::Initiative, id)]
    );
    assert_eq!(
        patches_from_initiative_event(&InitiativeTopicEvent::Purged {
            initiative_id: id,
            audience_user_ids: Vec::new(),
            folder_id: None,
            parent_folder_id: None,
        }),
        vec![delete(EntityType::Initiative, id)]
    );
}

#[test]
fn an_initiative_update_that_ended_access_removes_it_for_those_left_out() {
    use {project_core::events::InitiativeChange, project_core::models::InitiativeId};

    let id = InitiativeId::from_uuid(Uuid::from_u128(42));
    let removed = vec![
        MacroUserIdStr::try_from("macro|removed@example.com".to_string()).expect("valid user id"),
    ];
    let event = InitiativeTopicEvent::Updated(InitiativeChange {
        initiative_id: id,
        attribution: None,
        occurred_at: Utc::now(),
        lost_access: removed.clone(),
        folder_id: None,
        parent_folder_id: None,
        previous_parent_folder_id: None,
    });

    assert_eq!(
        patches_from_initiative_event(&event),
        vec![
            update(EntityType::Initiative, id),
            SoupRealtimePatch::only_for_former_accessors(
                Patch::Deleted(entity(EntityType::Initiative, id)),
                removed,
            ),
        ]
    );
}

#[test]
fn an_initiative_update_from_before_lost_access_existed_still_decodes() {
    let id = Uuid::from_u128(42);
    let event: InitiativeTopicEvent = serde_json::from_value(serde_json::json!({
        "event_type": "initiative.updated",
        "metadata": {
            "initiative_id": id,
            "attribution": null,
            "occurred_at": "2026-12-01T00:00:00Z",
        },
    }))
    .unwrap();
    let InitiativeTopicEvent::Updated(change) = &event else {
        panic!("an update");
    };
    assert!(change.lost_access.is_empty());
    assert_eq!(patches_from_initiative_event(&event).len(), 1);
}

#[test]
fn initiative_events_emit_backing_and_parent_folder_patches_for_drive() {
    use project_core::{events::InitiativeChange, models::InitiativeId};

    let init_id = InitiativeId::from_uuid(Uuid::from_u128(101));
    let folder_id = Uuid::from_u128(102);
    let old_parent = Uuid::from_u128(103);
    let new_parent = Uuid::from_u128(104);
    let removed = vec![
        MacroUserIdStr::try_from("macro|removed@example.com".to_string()).expect("valid user id"),
    ];

    let moved = InitiativeTopicEvent::Updated(InitiativeChange {
        initiative_id: init_id,
        attribution: None,
        occurred_at: Utc::now(),
        lost_access: removed.clone(),
        folder_id: Some(folder_id),
        parent_folder_id: Some(new_parent),
        previous_parent_folder_id: Some(old_parent),
    });
    assert_eq!(
        patches_from_initiative_event(&moved),
        vec![
            update(EntityType::Initiative, init_id),
            update(EntityType::Project, folder_id),
            update(EntityType::Project, new_parent),
            update(EntityType::Project, old_parent),
            SoupRealtimePatch::only_for_former_accessors(
                Patch::Deleted(entity(EntityType::Initiative, init_id)),
                removed.clone(),
            ),
            SoupRealtimePatch::only_for_former_accessors(
                Patch::Deleted(entity(EntityType::Project, folder_id)),
                removed,
            ),
        ]
    );

    let purged = InitiativeTopicEvent::Purged {
        initiative_id: init_id,
        audience_user_ids: Vec::new(),
        folder_id: Some(folder_id),
        parent_folder_id: Some(new_parent),
    };
    assert_eq!(
        patches_from_initiative_event(&purged),
        vec![
            delete(EntityType::Initiative, init_id),
            delete(EntityType::Project, folder_id),
            update(EntityType::Project, new_parent),
        ]
    );
}

#[test]
fn moving_a_task_between_projects_refreshes_the_task_and_both_projects() {
    use properties_types::{service::property_value::PropertyValue, shared::EntityReference};
    use system_properties_core::model::SystemPropertyKey;

    let project = |id: &str| {
        Some(PropertyValue::EntityRef(vec![EntityReference {
            entity_id: id.to_owned(),
            entity_type: PropertyEntityType::Initiative,
            specific_message_id: None,
        }]))
    };
    let event = PropertyTopicEvent::EntityPropertyUpdated(EntityPropertyUpdatedMetadata {
        inherited_from_project: None,
        entity_property_id: Uuid::now_v7(),
        entity_id: DOCUMENT_ID.to_string(),
        entity_type: PropertyEntityType::Task,
        property_definition_id: SystemPropertyKey::PROJECT_UUID,
        actor_user_id: Some(user()),
        actor: None,
        on_behalf_of: None,
        source: None,
        value: project("project-to"),
        previous_value: project("project-from"),
        updated_at: Utc::now(),
    });
    assert_eq!(
        patches_from_property_event(&event),
        vec![
            update(EntityType::Document, DOCUMENT_ID),
            update(EntityType::Initiative, "project-from"),
            update(EntityType::Initiative, "project-to"),
        ]
    );
    // A deleted project's internal cleanup refreshes only the task.
    let PropertyTopicEvent::EntityPropertyUpdated(mut cleanup) = event else {
        unreachable!()
    };
    cleanup.actor_user_id = None;
    cleanup.value = None;
    assert_eq!(
        patches_from_property_event(&PropertyTopicEvent::EntityPropertyUpdated(cleanup)),
        vec![update(EntityType::Document, DOCUMENT_ID)]
    );
}

struct NoPullRequestSessions;
impl PullRequestSessions for NoPullRequestSessions {
    async fn linked_sessions(&self, _: &str) -> Result<Vec<Entity<'static>>, Report> {
        Ok(Vec::new())
    }
}

#[test]
fn call_records_update_soup_and_recording_ready_does_not() {
    let call_id = Uuid::now_v7();
    let imported = CallTopicEvent::RecordImported(CallRecordImportedMetadata {
        call_id,
        owner: user(),
    });
    let patches = patches_from_call_event(&imported);
    assert_eq!(patches.len(), 1);
    assert!(matches!(patches[0].patch, Patch::Updated(_)));
    assert_eq!(patch_entity(&patches[0]).entity_type, EntityType::Call);
    assert_eq!(patch_entity(&patches[0]).entity_id, call_id.to_string());

    let summarized = CallTopicEvent::RecordSummarized(CallRecordSummarizedMetadata {
        call_id,
        channel_id: None,
        ai_name_generated: false,
    });
    assert!(patches_from_call_event(&summarized).is_empty());

    let recording = CallTopicEvent::RecordingReady(CallRecordingReadyMetadata {
        call_id,
        channel_id: None,
    });
    assert!(patches_from_call_event(&recording).is_empty());
}

#[test]
fn attendance_and_deletion_use_explicit_call_viewers() {
    let call_id = Uuid::now_v7();
    let attendance = CallTopicEvent::ListViewersUpdated(CallListViewersUpdatedMetadata {
        call_id,
        change: CallListChange::Updated,
        viewers: vec![user()],
    });
    assert_eq!(
        patches_from_call_event(&attendance),
        vec![SoupRealtimePatch::only_for(
            Patch::Updated(entity(EntityType::Call, call_id)),
            vec![user()]
        ),]
    );

    let deleted = CallTopicEvent::ListViewersUpdated(CallListViewersUpdatedMetadata {
        call_id,
        change: CallListChange::Deleted,
        viewers: vec![user()],
    });
    assert_eq!(
        patches_from_call_event(&deleted),
        vec![SoupRealtimePatch::only_for(
            Patch::Deleted(entity(EntityType::Call, call_id)),
            vec![user()]
        ),]
    );
}

struct NoNeighbors;
impl TaskDependencyNeighbors for NoNeighbors {
    async fn neighbors(&self, _: &[Uuid], _: bool) -> Result<Vec<Entity<'static>>, Report> {
        Ok(Vec::new())
    }
}
