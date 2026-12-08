//! Kafka consumer for entity events that change realtime Soup items.
//!
//! Delivery is best effort with bounded retries: offsets are committed after
//! successful domain processing or a logged terminal failure. Exhausted publication
//! retries discard the rest of that event so it cannot wedge a partition. Failed
//! linked-session lookups still allow direct PR record updates. Malformed and
//! recognized-but-irrelevant events are also committed. Cancellation leaves the
//! in-flight event uncommitted; partial delivery and replay can produce duplicates.

mod task_dependencies;

#[cfg(test)]
mod test;

use std::{collections::HashSet, future::Future, time::Duration};

use entity_kind::{Entity, EntityType};
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer};
use macro_event_broker_core::{
    MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use macro_user_id::user_id::MacroUserIdStr;
use messages_core::events::{MessageMacroEvent, MessageTopicEvent};
use messages_core::models::MessageParent;
use properties_types::EntityType as PropertyEntityType;
use properties_types::service::property_value::PropertyValue;
use rdkafka::consumer::CommitMode;
use rdkafka::message::{BorrowedMessage, Message as _};
use rootcause::prelude::{Report, ResultExt as _};
use soup_realtime_core::{
    models::{Patch, SoupRealtimePatch},
    ports::{PullRequestSessions, SoupRealtimeService, TaskDependencyNeighbors},
    service::SoupRealtimeServiceImpl,
};
use system_properties_core::model::SystemPropertyKey;
use tokio_retry::{Retry, strategy::ExponentialBackoff};
use tracing::Instrument as _;
use {
    agent_session_core::events::AgentSessionLifecycleEvent,
    agent_session_core::events::AgentSessionLifecycleMacroEvent,
    agent_session_core::events::SessionIdentity,
};
use {ai_chat_core::events::ChatMacroEvent, ai_chat_core::events::ChatTopicEvent};
use {
    call_core::events::CallListChange, call_core::events::CallMacroEvent,
    call_core::events::CallTopicEvent,
};
use {
    channels_core::broker_events::ChannelMacroEvent,
    channels_core::broker_events::ChannelTopicEvent, channels_core::models::ChannelType,
    channels_core::models::ReferencedShareItemType,
};
use {
    documents_core::events::DocumentMacroEvent, documents_core::events::DocumentTopicEvent,
    documents_core::events::InteractionReason,
};
use {email_core::events::EmailMacroEvent, email_core::events::EmailTopicEvent};
use {folder_core::events::ProjectMacroEvent, folder_core::events::ProjectTopicEvent};
use {
    github_pull_requests_core::broker::GithubPullRequestMacroEvent,
    github_pull_requests_core::broker::GithubPullRequestTopicEvent,
};
use {project_core::events::InitiativeMacroEvent, project_core::events::InitiativeTopicEvent};
use {properties_core::events::PropertyMacroEvent, properties_core::events::PropertyTopicEvent};
use {
    time_tracking_core::events::TimeEntryMacroEvent,
    time_tracking_core::events::TimeEntryTopicEvent,
};

/// Consumer group used for Soup-affecting entity event offsets.
struct SoupRealtimeConsumerGroup;

impl GroupName for SoupRealtimeConsumerGroup {
    const GROUP_NAME: &'static str = "soup-realtime";
    // `macro.messages` joined this group's subscription with no committed
    // offset; starting at its head avoids replaying the topic's retention.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
}

type SoupRealtimeKafkaAdapter = KafkaConsumerAdapter<SoupRealtimeConsumerGroup, DeclaredMacroEvent>;
type SoupRealtimeKafkaConsumer =
    MacroEventConsumerService<DeclaredMacroEvent, SoupRealtimeKafkaAdapter>;

macro_event_broker_core::declare_topics!(
    DeclaredMacroEvent:
        GithubPullRequestMacroEvent,
        DocumentMacroEvent,
        ProjectMacroEvent,
        ChatMacroEvent,
        EmailMacroEvent,
        ChannelMacroEvent,
        MessageMacroEvent,
        PropertyMacroEvent,
        InitiativeMacroEvent,
        CallMacroEvent,
        TimeEntryMacroEvent,
        AgentSessionLifecycleMacroEvent,
);

fn entity(entity_type: EntityType, entity_id: impl ToString) -> Entity<'static> {
    entity_type.with_entity_string(entity_id.to_string())
}

fn update(entity_type: EntityType, entity_id: impl ToString) -> SoupRealtimePatch {
    SoupRealtimePatch::for_entity(Patch::Updated(entity(entity_type, entity_id)))
}

fn delete(entity_type: EntityType, entity_id: impl ToString) -> SoupRealtimePatch {
    SoupRealtimePatch::for_entity(Patch::Deleted(entity(entity_type, entity_id)))
}

fn push_unique_patch_with_access_source(
    patches: &mut Vec<SoupRealtimePatch>,
    patch: Patch<Entity<'static>>,
    access_source: Entity<'static>,
) {
    if patch.value().entity_id.is_empty()
        || patches.iter().any(|candidate| candidate.patch == patch)
    {
        return;
    }
    patches.push(SoupRealtimePatch::new(patch, access_source));
}

fn push_unique_patch(patches: &mut Vec<SoupRealtimePatch>, patch: Patch<Entity<'static>>) {
    let access_source = patch.value().clone();
    push_unique_patch_with_access_source(patches, patch, access_source);
}

fn push_unique_update(
    patches: &mut Vec<SoupRealtimePatch>,
    entity_type: EntityType,
    entity_id: &str,
) {
    push_unique_patch(patches, Patch::Updated(entity(entity_type, entity_id)));
}

fn push_unique_delete(
    patches: &mut Vec<SoupRealtimePatch>,
    entity_type: EntityType,
    entity_id: &str,
) {
    push_unique_patch(patches, Patch::Deleted(entity(entity_type, entity_id)));
}

fn patches_from_document_event(event: &DocumentTopicEvent) -> Vec<SoupRealtimePatch> {
    let mut updates = Vec::new();
    match event {
        DocumentTopicEvent::Created(metadata) => {
            push_unique_update(&mut updates, EntityType::Document, &metadata.document_id);
            if let Some(project_id) = metadata.project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
        }
        DocumentTopicEvent::Updated(metadata) => {
            push_unique_update(&mut updates, EntityType::Document, &metadata.document_id);
            if let Some(project_id) = metadata.project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
            if metadata.previous_project_id.as_deref() != metadata.project_id.as_deref()
                && let Some(previous_project_id) = metadata.previous_project_id.as_deref()
            {
                push_unique_update(&mut updates, EntityType::Project, previous_project_id);
            }
            // Viewers a sharing change left out are no longer current
            // accessors, so they are named: the document leaves their lists.
            if !metadata.lost_access.is_empty() {
                updates.push(SoupRealtimePatch::only_for_former_accessors(
                    Patch::Deleted(entity(EntityType::Document, &metadata.document_id)),
                    metadata.lost_access.clone(),
                ));
            }
        }
        DocumentTopicEvent::Deleted(metadata) => {
            push_unique_delete(&mut updates, EntityType::Document, &metadata.document_id);
            if let Some(project_id) = metadata.project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
        }
        DocumentTopicEvent::Copied(metadata) => {
            push_unique_update(&mut updates, EntityType::Document, &metadata.document_id);
        }
        DocumentTopicEvent::Interaction(metadata)
            if metadata.reason == InteractionReason::Edited =>
        {
            push_unique_update(&mut updates, EntityType::Document, &metadata.document_id);
        }
        // Trashed ones leave open lists like the documents of a trashed folder;
        // kept ones stay where they are.
        DocumentTopicEvent::EmailAttachmentsReleased(metadata) => {
            for document_id in &metadata.trashed_document_ids {
                push_unique_delete(&mut updates, EntityType::Document, document_id);
            }
        }
        DocumentTopicEvent::Interaction(_)
        | DocumentTopicEvent::ContentUploaded(_)
        | DocumentTopicEvent::SyncContentUpdated(_)
        | DocumentTopicEvent::Purged(_) => {}
    }
    updates
}

fn patches_from_initiative_event(event: &InitiativeTopicEvent) -> Vec<SoupRealtimePatch> {
    let mut patches = Vec::new();
    match event {
        InitiativeTopicEvent::Created(change) => {
            patches.push(update(EntityType::Initiative, change.initiative_id));
            if let Some(folder_id) = change.folder_id {
                push_unique_update(&mut patches, EntityType::Project, &folder_id.to_string());
            }
            if let Some(parent_id) = change.parent_folder_id {
                push_unique_update(&mut patches, EntityType::Project, &parent_id.to_string());
            }
        }
        // Removed members and unshared viewers are no longer current
        // accessors, so they are named: the initiative leaves their lists.
        // One given access back before the event is consumed hears only the
        // update.
        InitiativeTopicEvent::Updated(change) => {
            patches.push(update(EntityType::Initiative, change.initiative_id));
            if let Some(folder_id) = change.folder_id {
                push_unique_update(&mut patches, EntityType::Project, &folder_id.to_string());
            }
            if let Some(parent_id) = change.parent_folder_id {
                push_unique_update(&mut patches, EntityType::Project, &parent_id.to_string());
            }
            if change.previous_parent_folder_id != change.parent_folder_id
                && let Some(prev_parent_id) = change.previous_parent_folder_id
            {
                push_unique_update(
                    &mut patches,
                    EntityType::Project,
                    &prev_parent_id.to_string(),
                );
            }
            if !change.lost_access.is_empty() {
                patches.push(SoupRealtimePatch::only_for_former_accessors(
                    Patch::Deleted(entity(EntityType::Initiative, change.initiative_id)),
                    change.lost_access.clone(),
                ));
                if let Some(folder_id) = change.folder_id {
                    patches.push(SoupRealtimePatch::only_for_former_accessors(
                        Patch::Deleted(entity(EntityType::Project, folder_id)),
                        change.lost_access.clone(),
                    ));
                }
            }
        }
        InitiativeTopicEvent::AppearanceChanged { change, .. } => {
            patches.push(update(EntityType::Initiative, change.initiative_id));
            if let Some(folder_id) = change.folder_id {
                push_unique_update(&mut patches, EntityType::Project, &folder_id.to_string());
            }
        }
        InitiativeTopicEvent::Purged {
            initiative_id,
            folder_id,
            parent_folder_id,
            ..
        } => {
            patches.push(delete(EntityType::Initiative, initiative_id));
            if let Some(folder_id) = folder_id {
                push_unique_delete(&mut patches, EntityType::Project, &folder_id.to_string());
            }
            if let Some(parent_id) = parent_folder_id {
                push_unique_update(&mut patches, EntityType::Project, &parent_id.to_string());
            }
        }
    }
    patches
}

fn patches_from_project_event(event: &ProjectTopicEvent) -> Vec<SoupRealtimePatch> {
    let mut updates = Vec::new();
    match event {
        ProjectTopicEvent::Created(metadata) => {
            push_unique_update(&mut updates, EntityType::Project, &metadata.project_id);
            if let Some(parent_id) = metadata.parent_project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, parent_id);
            }
        }
        ProjectTopicEvent::Updated(metadata) => {
            push_unique_update(&mut updates, EntityType::Project, &metadata.project_id);
            if let Some(previous_parent_id) = metadata.previous_parent_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, previous_parent_id);
            }
            if let Some(parent_id) = metadata.parent_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, parent_id);
            }
        }
        ProjectTopicEvent::Deleted(metadata) => {
            push_unique_delete(&mut updates, EntityType::Project, &metadata.project_id);
            for project_id in &metadata.deleted_project_ids {
                push_unique_delete(&mut updates, EntityType::Project, project_id);
            }
            for document_id in &metadata.deleted_document_ids {
                push_unique_delete(&mut updates, EntityType::Document, document_id);
            }
            for chat_id in &metadata.deleted_chat_ids {
                push_unique_delete(&mut updates, EntityType::Chat, chat_id);
            }
            if let Some(parent_id) = metadata.parent_project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, parent_id);
            }
        }
        ProjectTopicEvent::Restored(metadata) => {
            push_unique_update(&mut updates, EntityType::Project, &metadata.project_id);
            for project_id in &metadata.restored_project_ids {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
        }
        ProjectTopicEvent::PermanentlyDeleted(_) => {}
        ProjectTopicEvent::Uploaded(metadata) => {
            for project_id in &metadata.project_ids {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
        }
    }
    updates
}

fn patches_from_chat_event(event: &ChatTopicEvent) -> Vec<SoupRealtimePatch> {
    let mut updates = Vec::new();
    match event {
        ChatTopicEvent::Created(metadata) => {
            push_unique_update(&mut updates, EntityType::Chat, &metadata.chat_id);
            if let Some(project_id) = metadata.project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
        }
        ChatTopicEvent::Updated(metadata) => {
            push_unique_update(&mut updates, EntityType::Chat, &metadata.chat_id);
            if let Some(project_id) = metadata.project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
            if metadata.previous_project_id.as_deref() != metadata.project_id.as_deref()
                && let Some(previous_project_id) = metadata.previous_project_id.as_deref()
            {
                push_unique_update(&mut updates, EntityType::Project, previous_project_id);
            }
        }
        ChatTopicEvent::Deleted(metadata) => {
            push_unique_delete(&mut updates, EntityType::Chat, &metadata.chat_id);
            if let Some(project_id) = metadata.project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
        }
        ChatTopicEvent::PermanentlyDeleted(metadata) => {
            if let Some(project_id) = metadata.project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
        }
        ChatTopicEvent::Restored(metadata) => {
            push_unique_update(&mut updates, EntityType::Chat, &metadata.chat_id);
            if let Some(project_id) = metadata.project_id.as_deref() {
                push_unique_update(&mut updates, EntityType::Project, project_id);
            }
        }
        ChatTopicEvent::Copied(metadata) => {
            push_unique_update(&mut updates, EntityType::Chat, &metadata.chat_id);
        }
        ChatTopicEvent::MessageSent(metadata) => {
            push_unique_update(&mut updates, EntityType::Chat, &metadata.chat_id);
        }
        ChatTopicEvent::MessageDeleted(_) => {}
    }
    updates
}

fn patches_from_email_event(event: &EmailTopicEvent) -> Vec<SoupRealtimePatch> {
    let updated_thread = |thread_id| vec![update(EntityType::EmailThread, thread_id)];
    let deleted_thread = |thread_id| vec![delete(EntityType::EmailThread, thread_id)];

    match event {
        EmailTopicEvent::MessageReceived(metadata) => {
            if metadata.is_spam_or_trash {
                Vec::new()
            } else {
                updated_thread(metadata.thread_id)
            }
        }
        EmailTopicEvent::MessageDraftSynced(metadata) => {
            if metadata.is_spam_or_trash {
                Vec::new()
            } else {
                updated_thread(metadata.thread_id)
            }
        }
        EmailTopicEvent::MessageSent(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::MessageDeleted(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::MessageSendQueued(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::MessageSendCancelled(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::ThreadArchived(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::ThreadTrashed(metadata) => {
            if metadata.trashed {
                deleted_thread(metadata.thread_id)
            } else {
                updated_thread(metadata.thread_id)
            }
        }
        EmailTopicEvent::ThreadRead(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::ThreadStarred(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::ThreadSpamChanged(metadata) => {
            if metadata.spam {
                deleted_thread(metadata.thread_id)
            } else {
                updated_thread(metadata.thread_id)
            }
        }
        EmailTopicEvent::ThreadProjectChanged(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::ThreadLabelsUpdated(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::ThreadBackfilled(metadata) => updated_thread(metadata.thread_id),
        EmailTopicEvent::ThreadsReindexRequested(metadata) => metadata
            .thread_ids
            .iter()
            .map(|thread_id| update(EntityType::EmailThread, thread_id))
            .collect(),
        EmailTopicEvent::LinkConnected(_)
        | EmailTopicEvent::LinkDisconnected(_)
        | EmailTopicEvent::LinkReauthRequired(_) => Vec::new(),
    }
}

fn channel_and_thread_entities(
    channel_id: impl ToString,
    message_id: impl ToString,
    thread_id: Option<impl ToString>,
) -> Vec<SoupRealtimePatch> {
    let channel = entity(EntityType::Channel, channel_id);
    let thread = entity(
        EntityType::ChannelMessage,
        thread_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| message_id.to_string()),
    );
    vec![
        SoupRealtimePatch::for_entity(Patch::Updated(channel.clone())),
        SoupRealtimePatch::new(Patch::Updated(thread), channel),
    ]
}

fn soup_entity_type_from_channel_reference(entity_type: &str) -> Option<EntityType> {
    match ReferencedShareItemType::from_raw(entity_type)? {
        ReferencedShareItemType::AgentSession => Some(EntityType::AgentSession),
        // Databases use their own list and table-change gateway events.
        ReferencedShareItemType::Database => None,
        ReferencedShareItemType::Document => Some(EntityType::Document),
        ReferencedShareItemType::Chat => Some(EntityType::Chat),
        ReferencedShareItemType::Project => Some(EntityType::Project),
        ReferencedShareItemType::EmailThread => Some(EntityType::EmailThread),
        ReferencedShareItemType::Call => Some(EntityType::Call),
        // A shared event is previewed in place, never listed in the soup.
        ReferencedShareItemType::CalendarEvent => None,
        // Forms are not soup entities; a posted form renders as its card.
        ReferencedShareItemType::Form => None,
        // External chats are not soup entities; External lists them.
        ReferencedShareItemType::ExternalChat => None,
    }
}

fn push_channel_reference_update(
    patches: &mut Vec<SoupRealtimePatch>,
    channel: &Entity<'static>,
    entity_type: &str,
    entity_id: &str,
) {
    let Some(entity_type) = soup_entity_type_from_channel_reference(entity_type) else {
        return;
    };
    push_unique_patch_with_access_source(
        patches,
        Patch::Updated(entity(entity_type, entity_id)),
        channel.clone(),
    );
}

fn patches_from_channel_event(event: &ChannelTopicEvent) -> Vec<SoupRealtimePatch> {
    match event {
        ChannelTopicEvent::PictureChanged(metadata) => {
            vec![update(EntityType::Channel, metadata.channel_id)]
        }
        ChannelTopicEvent::Updated(metadata) => {
            vec![update(EntityType::Channel, metadata.channel_id)]
        }
        // The added are named: the members' roster may be read from before
        // they joined.
        ChannelTopicEvent::ParticipantAdded(metadata) => {
            vec![
                update(EntityType::Channel, metadata.channel_id)
                    .with_named_recipients(metadata.added_user_ids.clone()),
            ]
        }
        // The remaining members see the roster change. The removed are no
        // longer current accessors, so they are named: a team or public
        // channel stays readable to them (as one they have not joined), any
        // other channel is gone from what they can see. One added back before
        // the event is consumed is a member again and hears only the members'
        // update; both read the roster as it is when they are delivered.
        ChannelTopicEvent::ParticipantRemoved(metadata) => {
            let channel = entity(EntityType::Channel, metadata.channel_id);
            let for_removed = match metadata.channel_type {
                ChannelType::Team | ChannelType::Public => Patch::Updated(channel),
                ChannelType::Private | ChannelType::DirectMessage => Patch::Deleted(channel),
            };
            vec![
                update(EntityType::Channel, metadata.channel_id),
                SoupRealtimePatch::only_for_former_accessors(
                    for_removed,
                    metadata.removed_user_ids.clone(),
                ),
            ]
        }
        ChannelTopicEvent::Created(metadata) => {
            vec![update(EntityType::Channel, metadata.channel_id)]
        }
        // The delete removes every membership first, so current access names no one.
        ChannelTopicEvent::Deleted(metadata) => vec![
            delete(EntityType::Channel, metadata.channel_id)
                .with_named_recipients(metadata.participant_user_ids.clone()),
        ],
        // A request to join changes neither the channel nor its membership.
        ChannelTopicEvent::AccessRequested(_) => Vec::new(),
    }
}

/// Refresh call rows that can enter or leave a viewer's lists.
fn patches_from_call_event(event: &CallTopicEvent) -> Vec<SoupRealtimePatch> {
    let call_id = match event {
        CallTopicEvent::RecordImported(metadata) => metadata.call_id,
        CallTopicEvent::Started(metadata) => metadata.call_id,
        CallTopicEvent::RecordArchived(metadata) => metadata.call_id,
        CallTopicEvent::RecordUpdated(metadata) => metadata.call_id,
        CallTopicEvent::ListViewersUpdated(metadata) => {
            // Updates still hydrate through the viewer-scoped Soup loader.
            let entity = entity(EntityType::Call, metadata.call_id);
            let patch = match metadata.change {
                CallListChange::Updated => Patch::Updated(entity),
                CallListChange::Deleted => Patch::Deleted(entity),
            };
            return vec![SoupRealtimePatch::only_for(patch, metadata.viewers.clone())];
        }
        CallTopicEvent::RecordDeleted(metadata) => {
            // Older producers name only the actor. The separate audience event
            // reaches viewers whose grants were removed by this deletion.
            let Some(actor) = &metadata.actor_user_id else {
                return Vec::new();
            };
            return vec![SoupRealtimePatch::only_for(
                Patch::Deleted(entity(EntityType::Call, metadata.call_id)),
                vec![actor.clone()],
            )];
        }
        CallTopicEvent::RecordSummarized(_) | CallTopicEvent::RecordingReady(_) => {
            return Vec::new();
        }
    };
    vec![update(EntityType::Call, call_id)]
}

/// Message facts carry their parent. Channel messages are Soup items, so a
/// channel post, edit, deletion, or attachment change patches the channel
/// and its thread; document discussions are not Soup items and patch nothing.
fn patches_from_message_event(event: &MessageTopicEvent) -> Vec<SoupRealtimePatch> {
    let channel = |parent: &MessageParent| match parent {
        MessageParent::Channel(channel_id) => Some(*channel_id),
        _ => None,
    };
    match event {
        MessageTopicEvent::Posted(metadata) => {
            let Some(channel_id) = channel(&metadata.parent) else {
                return Vec::new();
            };
            let mut patches =
                channel_and_thread_entities(channel_id, metadata.message_id, metadata.thread_id);
            let channel = entity(EntityType::Channel, channel_id);
            for mention in &metadata.mentions {
                push_channel_reference_update(
                    &mut patches,
                    &channel,
                    &mention.entity_type,
                    &mention.entity_id,
                );
            }
            patches
        }
        MessageTopicEvent::Patched(metadata) => match channel(&metadata.parent) {
            Some(channel_id) => {
                channel_and_thread_entities(channel_id, metadata.message_id, metadata.thread_id)
            }
            None => Vec::new(),
        },
        MessageTopicEvent::Deleted(metadata) => {
            let Some(channel_id) = channel(&metadata.parent) else {
                return Vec::new();
            };
            let channel = entity(EntityType::Channel, channel_id);
            let thread_patch = match metadata.thread_id {
                Some(thread_id) => Patch::Updated(entity(EntityType::ChannelMessage, thread_id)),
                None => Patch::Deleted(entity(EntityType::ChannelMessage, metadata.message_id)),
            };
            vec![
                SoupRealtimePatch::for_entity(Patch::Updated(channel.clone())),
                SoupRealtimePatch::new(thread_patch, channel),
            ]
        }
        MessageTopicEvent::AttachmentCreated(metadata) => {
            let Some(channel_id) = channel(&metadata.parent) else {
                return Vec::new();
            };
            let channel = entity(EntityType::Channel, channel_id);
            let mut patches = vec![SoupRealtimePatch::for_entity(Patch::Updated(
                channel.clone(),
            ))];
            for attachment in &metadata.attachments {
                push_channel_reference_update(
                    &mut patches,
                    &channel,
                    &attachment.entity_type,
                    &attachment.entity_id,
                );
            }
            patches
        }
        MessageTopicEvent::AttachmentRemoved(metadata) => channel(&metadata.parent)
            .map(|channel_id| vec![update(EntityType::Channel, channel_id)])
            .unwrap_or_default(),
        // Mentions carry no entity change beyond the posted fact emitted
        // alongside them. Reactions reach open clients through live message
        // delivery and change no Soup item.
        MessageTopicEvent::Mentioned(_)
        | MessageTopicEvent::ReactionAdded(_)
        | MessageTopicEvent::ReactionRemoved(_) => Vec::new(),
    }
}

fn soup_entity_type_from_property(entity_type: PropertyEntityType) -> Option<EntityType> {
    match entity_type {
        PropertyEntityType::CalendarEvent => Some(EntityType::CalendarEvent),
        PropertyEntityType::CallRecord => Some(EntityType::Call),
        PropertyEntityType::Chat => Some(EntityType::Chat),
        PropertyEntityType::Company => Some(EntityType::CrmCompany),
        PropertyEntityType::Document | PropertyEntityType::Task => Some(EntityType::Document),
        PropertyEntityType::Project => Some(EntityType::Project),
        PropertyEntityType::Thread => Some(EntityType::EmailThread),
        PropertyEntityType::Initiative => Some(EntityType::Initiative),
        PropertyEntityType::DatabaseRow => Some(EntityType::DatabaseRow),
        PropertyEntityType::Contact => Some(EntityType::CrmContact),
        // Soup channels do not expose properties; users are not Soup items.
        PropertyEntityType::Channel | PropertyEntityType::User => None,
    }
}

fn property_update(entity_type: PropertyEntityType, entity_id: &str) -> Vec<SoupRealtimePatch> {
    soup_entity_type_from_property(entity_type)
        .map(|entity_type| update(entity_type, entity_id))
        .into_iter()
        .collect()
}

fn patches_from_property_event(event: &PropertyTopicEvent) -> Vec<SoupRealtimePatch> {
    match event {
        PropertyTopicEvent::EntityPropertyUpdated(metadata) => {
            let mut patches = property_update(metadata.entity_type, &metadata.entity_id);
            // Deleting a project clears its tasks with internal, unattributed writes
            // after publishing Purged; refreshing that project here could replace the
            // deletion with a stale replica row.
            let attributed = metadata.actor_user_id.is_some()
                || metadata.actor.is_some()
                || metadata.on_behalf_of.is_some();
            if metadata.entity_type == PropertyEntityType::Task
                && metadata.property_definition_id == SystemPropertyKey::PROJECT_UUID
                && attributed
            {
                // The projects the task left and joined change their task lists.
                for value in [&metadata.previous_value, &metadata.value]
                    .into_iter()
                    .flatten()
                {
                    let PropertyValue::EntityRef(references) = value else {
                        continue;
                    };
                    for reference in references {
                        push_unique_update(
                            &mut patches,
                            EntityType::Initiative,
                            &reference.entity_id,
                        );
                    }
                }
            }
            patches
        }
        PropertyTopicEvent::EntityPropertyDeleted(metadata) => {
            property_update(metadata.entity_type, &metadata.entity_id)
        }
        PropertyTopicEvent::EntityPropertiesCleared(metadata)
            if metadata.entity_type == PropertyEntityType::Initiative
                && metadata.actor_user_id.is_none()
                && metadata.actor.is_none()
                && metadata.on_behalf_of.is_none() =>
        {
            // Initiative deletion clears properties with an internal receipt after
            // publishing Purged. The topics have no shared ordering; refreshing here
            // could replace the deletion with a stale replica row. User/bot clears
            // remain ordinary property updates below.
            Vec::new()
        }
        PropertyTopicEvent::EntityPropertiesCleared(metadata) => {
            property_update(metadata.entity_type, &metadata.entity_id)
        }
        PropertyTopicEvent::Created(_)
        | PropertyTopicEvent::Deleted(_)
        | PropertyTopicEvent::OptionCreated(_)
        | PropertyTopicEvent::OptionUpdated(_)
        | PropertyTopicEvent::OptionDeleted(_) => Vec::new(),
    }
}

/// A logged, changed or deleted entry changes its task's Time logged, so every
/// time entry event refreshes the task's row.
fn patches_from_time_entry_event(event: &TimeEntryTopicEvent) -> Vec<SoupRealtimePatch> {
    match event {
        TimeEntryTopicEvent::Logged(change)
        | TimeEntryTopicEvent::Updated(change)
        | TimeEntryTopicEvent::Deleted(change) => {
            vec![update(EntityType::Document, &change.task_id)]
        }
    }
}

/// The owner and everyone who prompted the session, named because the
/// audience lookup can lag a session that was just created, and finds no one
/// for a session already deleted.
fn session_stakeholders(identity: &SessionIdentity) -> Vec<MacroUserIdStr<'static>> {
    let mut users = identity.audience.clone();
    users.push(identity.owner_id.clone());
    users
}

/// A session entering lists (created, or a warm session claimed) and leaving
/// them (deleted). Every other change to a listed field reaches viewers
/// through the session service's realtime (`agent_session`'s
/// `SessionListRealtime`), so it is not patched again here.
fn patches_from_agent_session_event(event: &AgentSessionLifecycleEvent) -> Vec<SoupRealtimePatch> {
    match event {
        AgentSessionLifecycleEvent::Opened(metadata) => vec![
            update(EntityType::AgentSession, metadata.identity.session_id)
                .with_named_recipients(session_stakeholders(&metadata.identity)),
        ],
        // The delete removed the session's access rows, so current access
        // names no one.
        AgentSessionLifecycleEvent::Deleted(metadata) => vec![SoupRealtimePatch::only_for(
            Patch::Deleted(entity(
                EntityType::AgentSession,
                metadata.identity.session_id,
            )),
            session_stakeholders(&metadata.identity),
        )],
        AgentSessionLifecycleEvent::TurnStarted(_)
        | AgentSessionLifecycleEvent::TurnEnded(_)
        | AgentSessionLifecycleEvent::CommandRejected(_)
        | AgentSessionLifecycleEvent::Settled(_)
        | AgentSessionLifecycleEvent::WaitingForInput(_)
        | AgentSessionLifecycleEvent::InputReceived(_)
        | AgentSessionLifecycleEvent::Stopped(_)
        | AgentSessionLifecycleEvent::Renamed(_) => Vec::new(),
    }
}

fn patches_from_event(event: &DeclaredMacroEvent) -> Vec<SoupRealtimePatch> {
    match event {
        DeclaredMacroEvent::GithubPullRequestMacroEvent(event) => {
            let GithubPullRequestTopicEvent::Updated(change) = &event.event().event;
            change
                .foreign_entity_ids
                .iter()
                .map(|id| update(EntityType::ForeignEntity, id))
                .collect()
        }
        DeclaredMacroEvent::DocumentMacroEvent(event) => {
            patches_from_document_event(&event.event().event)
        }
        DeclaredMacroEvent::ProjectMacroEvent(event) => {
            patches_from_project_event(&event.event().event)
        }
        DeclaredMacroEvent::ChatMacroEvent(event) => patches_from_chat_event(&event.event().event),
        DeclaredMacroEvent::EmailMacroEvent(event) => {
            patches_from_email_event(&event.event().event)
        }
        DeclaredMacroEvent::ChannelMacroEvent(event) => {
            patches_from_channel_event(&event.event().event)
        }
        DeclaredMacroEvent::InitiativeMacroEvent(event) => {
            patches_from_initiative_event(&event.event().event)
        }
        DeclaredMacroEvent::MessageMacroEvent(event) => {
            patches_from_message_event(&event.event().event)
        }
        DeclaredMacroEvent::PropertyMacroEvent(event) => {
            patches_from_property_event(&event.event().event)
        }
        DeclaredMacroEvent::CallMacroEvent(event) => patches_from_call_event(&event.event().event),
        DeclaredMacroEvent::TimeEntryMacroEvent(event) => {
            patches_from_time_entry_event(&event.event().event)
        }
        DeclaredMacroEvent::AgentSessionLifecycleMacroEvent(event) => {
            patches_from_agent_session_event(&event.event().event)
        }
    }
}

/// Total publication attempts per batch before discarding its source event.
const MAX_NOTIFY_ATTEMPTS: usize = 5;

/// Patches whose recipients are resolved in one lookup and retried as a unit.
///
/// Bounds the lookups a large folder event makes, and the duplicates a retry
/// republishes.
const NOTIFY_BATCH_SIZE: usize = 500;

/// Retries after one, two, four, and eight seconds.
fn notify_retry_strategy() -> impl Iterator<Item = Duration> {
    ExponentialBackoff::from_millis(2)
        .factor(500)
        .take(MAX_NOTIFY_ATTEMPTS - 1)
}

/// Commit-safe outcome after processing one entity event.
enum EventOutcome {
    /// Every affected item was successfully published through the domain service.
    Notified,
    /// A recognized event does not change a Soup-visible entity.
    Ignored,
    /// A batch exhausted its retries; the remaining event was logged and discarded.
    Dropped,
}

#[tracing::instrument(
    skip(service, sessions, neighbors, event, commit),
    fields(
        entity_count = tracing::field::Empty,
        recipient_lookup_count = tracing::field::Empty,
        recipient_set_count = tracing::field::Empty,
        publish_count = tracing::field::Empty,
    )
)]
async fn process_event<S: SoupRealtimeService, L: PullRequestSessions>(
    service: &S,
    sessions: &L,
    neighbors: &impl TaskDependencyNeighbors,
    event: &DeclaredMacroEvent,
    commit: impl FnOnce(),
) -> EventOutcome {
    let mut patches = patches_from_event(event);
    if let DeclaredMacroEvent::GithubPullRequestMacroEvent(event) = event {
        let GithubPullRequestTopicEvent::Updated(update) = &event.event().event;
        match Retry::start(notify_retry_strategy(), || {
            soup_realtime_core::service::pull_request_patches(
                sessions,
                &update.github_key,
                update
                    .foreign_entity_ids
                    .iter()
                    .map(|id| entity(EntityType::ForeignEntity, id)),
            )
        })
        .await
        {
            Ok(expanded) => patches = expanded,
            Err(error) => {
                tracing::error!(
                    error=?error,
                    github_key=%update.github_key,
                    attempts=MAX_NOTIFY_ATTEMPTS,
                    "skipping linked session updates after lookup retries; publishing PR records"
                );
            }
        }
    }
    // Neighbor hydration is best effort and shares one short deadline across
    // every batch, so an unavailable graph cannot stall the serial consumer.
    let mut expanded = patches.clone();
    match tokio::time::timeout(
        Duration::from_millis(250),
        task_dependencies::expand(neighbors, event, &mut expanded),
    )
    .await
    {
        Ok(Ok(())) => patches = expanded,
        Ok(Err(error)) => tracing::warn!(
            error=?error,
            "skipping task dependency neighbors; publishing direct patches"
        ),
        Err(_) => {
            tracing::warn!("task dependency neighbor deadline exceeded; publishing direct patches")
        }
    }
    let mut outcome = if patches.is_empty() {
        tracing::trace!("ignoring event without a Soup patch");
        EventOutcome::Ignored
    } else {
        EventOutcome::Notified
    };

    let patch_count = patches.len();
    let mut recipient_lookup_count = 0_usize;
    let mut recipient_sets = HashSet::new();
    let mut publish_count = 0_usize;
    for (index, batch) in patches.chunks(NOTIFY_BATCH_SIZE).enumerate() {
        let result = Retry::start(notify_retry_strategy(), || {
            recipient_lookup_count += 1;
            service.notify_users(batch.to_vec())
        })
        .await
        .inspect_err(|error| {
            tracing::error!(
                error = ?error,
                batch_index = index,
                batch_patch_count = batch.len(),
                attempts = MAX_NOTIFY_ATTEMPTS,
                skipped_patch_count = patch_count.saturating_sub((index + 1) * NOTIFY_BATCH_SIZE),
                "discarding realtime Soup source event after exhausting notification retries"
            );
        });
        match result {
            Ok(delivery) => {
                recipient_sets.extend(delivery.recipient_sets);
                publish_count += delivery.publish_count;
            }
            Err(_) => {
                outcome = EventOutcome::Dropped;
                break;
            }
        }
    }

    let span = tracing::Span::current();
    span.record("entity_count", patch_count);
    span.record("recipient_lookup_count", recipient_lookup_count);
    span.record("recipient_set_count", recipient_sets.len());
    span.record("publish_count", publish_count);

    commit();
    outcome
}

fn commit_logged(consumer: &SoupRealtimeKafkaConsumer, message: &BorrowedMessage<'_>) {
    let _ = consumer
        .inner()
        .commit_message(message, CommitMode::Async)
        .inspect_err(|error| {
            tracing::error!(
                error = ?error,
                topic = message.topic(),
                partition = message.partition(),
                offset = message.offset(),
                "failed to commit realtime Soup source offset"
            );
        });
}

/// Runs `service`'s Soup-affecting entity event consumer until `shutdown`
/// resolves.
///
/// The consumer subscribes to every existing entity topic with events that
/// can change a Soup item under the `soup-realtime` group. It commits malformed
/// and recognized-but-ignored events immediately. An affecting event's patches
/// are published in batches of up to 500, each with one recipient lookup, and
/// the event is committed after every batch succeeds or a batch exhausts its
/// five publication attempts.
/// Exhaustion logs an error and discards the remaining event before committing,
/// intentionally preferring consumer progress over delivery during persistent
/// failures. Shutdown during processing or retry backoff leaves the event
/// uncommitted for replay.
#[tracing::instrument(skip(service, sessions, neighbors, shutdown), fields(brokers), err)]
pub async fn run_entity_update_consumer(
    service: &SoupRealtimeServiceImpl,
    brokers: &str,
    sessions: &impl PullRequestSessions,
    neighbors: &impl TaskDependencyNeighbors,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), Report> {
    let consumer = KafkaEventConsumer::<SoupRealtimeConsumerGroup>::from_env(brokers)?;
    let consumer = KafkaConsumerAdapter::<SoupRealtimeConsumerGroup, ()>::new(consumer)
        .subscribe::<DeclaredMacroEvent>()
        .context("failed to subscribe to Soup-affecting entity topics")?;
    let consumer = SoupRealtimeKafkaConsumer::new(consumer);
    tracing::info!(
        topics = ?DeclaredMacroEvent::topics(),
        group = SoupRealtimeConsumerGroup::GROUP_NAME,
        "realtime Soup entity consumer listening"
    );

    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                tracing::info!("realtime Soup entity consumer shutting down");
                break;
            }
            result = consumer.recv() => {
                let Ok(message) = result else { continue; };
                let kafka_message = &**message.inner();
                // Parent each event on its producer's trace, so a folder's
                // fan-out reads in the trace of the request that changed it
                // instead of under the consumer's lifetime span.
                let consumer_span = kafka_util::consumer_span(
                    kafka_message,
                    SoupRealtimeConsumerGroup::GROUP_NAME,
                );
                let span = tracing::info_span!(
                    parent: &consumer_span,
                    "realtime_soup_source_event",
                    topic = kafka_message.topic(),
                    partition = kafka_message.partition(),
                    offset = kafka_message.offset(),
                    key = kafka_message.key().and_then(|key| std::str::from_utf8(key).ok()),
                );
                let decoded = {
                    let _guard = span.enter();
                    message.decode_payload()
                };
                let event = match decoded {
                    Ok(event) => event,
                    Err(_) => {
                        commit_logged(&consumer, kafka_message);
                        continue;
                    }
                };

                // Do not advance until delivery succeeds or the event reaches
                // the logged terminal-drop outcome after bounded retries.
                tokio::select! {
                    biased;
                    _ = &mut shutdown => break,
                    _ = process_event(service, sessions, neighbors, &event, || {
                        commit_logged(&consumer, kafka_message);
                    }).instrument(span) => {}
                }
            }
        }
    }

    Ok(())
}
