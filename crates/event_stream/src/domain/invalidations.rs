//! Which cached access facts a broker event changes.
//!
//! Each process applies them as it consumes the event (alone, for internal
//! events), so it evicts them before delivering anything after.

#[cfg(test)]
mod test;

use crate::domain::models::{Invalidation, StreamRecord};
use crate::domain::normalize::{NormalizeError, normalize};
use crate::topics::StreamMacroEvent;
use bots::domain::events::BotTopicEvent;
use call::domain::events::CallTopicEvent;
use channels::domain::broker_events::ChannelTopicEvent;
use chat::domain::events::ChatTopicEvent;
use databases::domain::events::DatabaseTopicEvent;
use documents::domain::events::DocumentTopicEvent;
use event_access::EntityType;
use forms::domain::events::FormTopicEvent;
use initiative::domain::events::InitiativeTopicEvent;
use macro_event_broker::MacroEvent as _;
use projects::domain::events::ProjectTopicEvent;
use teams::domain::events::TeamTopicEvent;

/// The access facts `event` changes.
pub fn invalidations(event: &StreamMacroEvent) -> Vec<Invalidation> {
    match event {
        // Sharing an entity with a channel (`shareWithChannel`, a message
        // reference) publishes no event, and the producers' share flags miss
        // it, so every structural event of a shareable entity evicts it: the
        // next event about it, such as a rename after a share, is resolved
        // against current access. High-frequency events (interactions,
        // content saves, table writes, responses, chat messages) do not
        // evict; their entity's cache lapses in 5 s at most.
        StreamMacroEvent::DocumentMacroEvent(event) => match &event.event().event {
            DocumentTopicEvent::Created(metadata) => {
                entity(EntityType::Document, &metadata.document_id)
            }
            DocumentTopicEvent::Updated(metadata) => {
                entity(EntityType::Document, &metadata.document_id)
            }
            DocumentTopicEvent::Copied(metadata) => {
                entity(EntityType::Document, &metadata.document_id)
            }
            DocumentTopicEvent::Deleted(_)
            | DocumentTopicEvent::ContentUploaded(_)
            | DocumentTopicEvent::SyncContentUpdated(_)
            | DocumentTopicEvent::Purged(_)
            | DocumentTopicEvent::EmailAttachmentsReleased(_)
            | DocumentTopicEvent::Interaction(_) => Vec::new(),
        },
        StreamMacroEvent::ProjectMacroEvent(event) => match &event.event().event {
            ProjectTopicEvent::Created(metadata) => {
                entity(EntityType::Project, &metadata.project_id)
            }
            ProjectTopicEvent::Updated(metadata) => {
                entity(EntityType::Project, &metadata.project_id)
            }
            ProjectTopicEvent::Restored(metadata) => {
                entity(EntityType::Project, &metadata.project_id)
            }
            ProjectTopicEvent::Uploaded(metadata) => {
                entity(EntityType::Project, &metadata.root_project_id)
            }
            ProjectTopicEvent::Deleted(_) | ProjectTopicEvent::PermanentlyDeleted(_) => Vec::new(),
        },
        StreamMacroEvent::ChatMacroEvent(event) => match &event.event().event {
            ChatTopicEvent::Created(metadata) => entity(EntityType::Chat, &metadata.chat_id),
            ChatTopicEvent::Updated(metadata) => entity(EntityType::Chat, &metadata.chat_id),
            ChatTopicEvent::Restored(metadata) => entity(EntityType::Chat, &metadata.chat_id),
            ChatTopicEvent::Copied(metadata) => entity(EntityType::Chat, &metadata.chat_id),
            ChatTopicEvent::Deleted(_)
            | ChatTopicEvent::PermanentlyDeleted(_)
            | ChatTopicEvent::MessageSent(_)
            | ChatTopicEvent::MessageDeleted(_) => Vec::new(),
        },
        StreamMacroEvent::DatabaseMacroEvent(event) => match &event.event().event {
            DatabaseTopicEvent::Created(metadata) => {
                entity(EntityType::Database, metadata.database_id)
            }
            DatabaseTopicEvent::Renamed(metadata) => {
                entity(EntityType::Database, metadata.database_id)
            }
            DatabaseTopicEvent::Restored(metadata) => {
                entity(EntityType::Database, metadata.database_id)
            }
            DatabaseTopicEvent::SharingChanged(metadata) => {
                entity(EntityType::Database, metadata.database_id)
            }
            DatabaseTopicEvent::AppearanceChanged { database_id, .. } => {
                entity(EntityType::Database, database_id)
            }
            DatabaseTopicEvent::Trashed(_)
            | DatabaseTopicEvent::Purged(_)
            | DatabaseTopicEvent::TablesChanged(_) => Vec::new(),
        },
        StreamMacroEvent::FormMacroEvent(event) => match &event.event().event {
            FormTopicEvent::Created(metadata) => entity(EntityType::Form, metadata.form_id),
            FormTopicEvent::Renamed(metadata) => entity(EntityType::Form, metadata.form_id),
            FormTopicEvent::Restored(metadata) => entity(EntityType::Form, metadata.form_id),
            FormTopicEvent::SharingChanged(metadata) => entity(EntityType::Form, metadata.form_id),
            FormTopicEvent::AppearanceChanged { form_id, .. } => entity(EntityType::Form, form_id),
            FormTopicEvent::Trashed(_)
            | FormTopicEvent::Purged(_)
            | FormTopicEvent::ResponseSubmitted(_) => Vec::new(),
        },
        StreamMacroEvent::InitiativeMacroEvent(event) => match &event.event().event {
            InitiativeTopicEvent::Created(change) | InitiativeTopicEvent::Updated(change) => {
                entity(EntityType::Initiative, change.initiative_id)
            }
            InitiativeTopicEvent::AppearanceChanged { change, .. } => {
                entity(EntityType::Initiative, change.initiative_id)
            }
            InitiativeTopicEvent::Purged { .. } => Vec::new(),
        },
        StreamMacroEvent::ChannelMacroEvent(event) => match &event.event().event {
            ChannelTopicEvent::ParticipantAdded(metadata) => channel(metadata.channel_id),
            ChannelTopicEvent::ParticipantRemoved(metadata) => channel(metadata.channel_id),
            ChannelTopicEvent::Deleted(metadata) => channel(metadata.channel_id),
            // Also published when a channel becomes a team channel, which
            // changes the team that holds access to it.
            ChannelTopicEvent::Updated(metadata) => channel(metadata.channel_id),
            ChannelTopicEvent::Created(_)
            | ChannelTopicEvent::PictureChanged(_)
            | ChannelTopicEvent::AccessRequested(_) => Vec::new(),
        },
        StreamMacroEvent::TeamMacroEvent(event) => match &event.event().event {
            TeamTopicEvent::MemberJoined(metadata) => vec![Invalidation::Team {
                team_id: metadata.team_id,
                user_id: Some(metadata.member_id.clone()),
            }],
            TeamTopicEvent::MemberRemoved(metadata) => vec![Invalidation::Team {
                team_id: metadata.team_id,
                user_id: Some(metadata.member_id.clone()),
            }],
            TeamTopicEvent::MemberRoleChanged(metadata) => vec![Invalidation::Team {
                team_id: metadata.team_id,
                user_id: Some(metadata.member_id.clone()),
            }],
            TeamTopicEvent::Deleted(metadata) => vec![Invalidation::Team {
                team_id: metadata.team_id,
                user_id: None,
            }],
            TeamTopicEvent::Created(_)
            | TeamTopicEvent::Updated(_)
            | TeamTopicEvent::InviteCreated(_)
            | TeamTopicEvent::InviteRejected(_)
            | TeamTopicEvent::InviteRevoked(_)
            | TeamTopicEvent::AutoJoinDomainToggled(_) => Vec::new(),
        },
        StreamMacroEvent::CallMacroEvent(event) => match &event.event().event {
            // An attendance, access or deletion change of the call.
            CallTopicEvent::ListViewersUpdated(metadata) => {
                entity(EntityType::Call, metadata.call_id)
            }
            CallTopicEvent::Started(_)
            | CallTopicEvent::RecordArchived(_)
            | CallTopicEvent::RecordUpdated(_)
            | CallTopicEvent::RecordDeleted(_)
            | CallTopicEvent::RecordSummarized(_)
            | CallTopicEvent::RecordingReady(_)
            | CallTopicEvent::RecordImported(_) => Vec::new(),
        },
        StreamMacroEvent::BotMacroEvent(event) => match &event.event().event {
            BotTopicEvent::Deleted(metadata) => vec![Invalidation::BotDeleted {
                bot_id: metadata.bot_id.as_uuid(),
            }],
            BotTopicEvent::Created(_) | BotTopicEvent::Updated(_) => Vec::new(),
        },
        StreamMacroEvent::CallNotificationMacroEvent(_)
        | StreamMacroEvent::MessageMacroEvent(_)
        | StreamMacroEvent::WebhookMacroEvent(_)
        | StreamMacroEvent::AgentSessionMacroEvent(_)
        | StreamMacroEvent::AgentSessionLifecycleMacroEvent(_)
        | StreamMacroEvent::UserMacroEvent(_)
        | StreamMacroEvent::PasswordMacroEvent(_)
        | StreamMacroEvent::PropertyMacroEvent(_)
        | StreamMacroEvent::GithubPullRequestMacroEvent(_)
        | StreamMacroEvent::EmailMacroEvent(_)
        | StreamMacroEvent::CalendarMacroEvent(_)
        | StreamMacroEvent::ActivityMacroEvent(_)
        | StreamMacroEvent::JsonNotificationMacroEvent(_)
        | StreamMacroEvent::MentionMacroEvent(_)
        | StreamMacroEvent::GithubWebhookMacroEvent(_)
        | StreamMacroEvent::AgentMailMacroEvent(_)
        | StreamMacroEvent::TimeEntryMacroEvent(_)
        | StreamMacroEvent::AgentApprovalMacroEvent(_) => Vec::new(),
    }
}

fn entity(entity_type: EntityType, entity_id: impl ToString) -> Vec<Invalidation> {
    vec![Invalidation::Entity {
        entity_type,
        entity_id: entity_id.to_string(),
    }]
}

fn channel(channel_id: impl ToString) -> Vec<Invalidation> {
    vec![Invalidation::Entity {
        entity_type: EntityType::Channel,
        entity_id: channel_id.to_string(),
    }]
}

/// The stream record for one decoded event: its public form, if any, and the
/// access facts it changes. `None` when it has neither.
pub fn stream_record(event: &StreamMacroEvent) -> Result<Option<StreamRecord>, NormalizeError> {
    let public = match event {
        StreamMacroEvent::DocumentMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::ChannelMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::CallNotificationMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::MessageMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::WebhookMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::AgentSessionMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::AgentSessionLifecycleMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::UserMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::PasswordMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::ProjectMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::ChatMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::DatabaseMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::FormMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::InitiativeMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::PropertyMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::CallMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::GithubPullRequestMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::EmailMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::CalendarMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::ActivityMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::JsonNotificationMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::MentionMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::GithubWebhookMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::TeamMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::BotMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::AgentMailMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::TimeEntryMacroEvent(event) => normalize(event.event())?,
        StreamMacroEvent::AgentApprovalMacroEvent(event) => normalize(event.event())?,
    };
    let invalidations = invalidations(event);
    if public.is_none() && invalidations.is_empty() {
        return Ok(None);
    }
    Ok(Some(StreamRecord {
        event: public,
        invalidations,
    }))
}
