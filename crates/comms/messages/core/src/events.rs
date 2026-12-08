//! Committed message facts shared by consumers independently of transport.
//!
//! One metadata struct per fact, mirroring the channel-only events on the
//! `macro.channels` topic so consumers can move from those to the parent-aware
//! facts without losing fields. Only `channel_type` is absent: it exists for
//! channel parents alone and consumers resolve it from the parent.

#[cfg(feature = "broker")]
use macro_event_broker_core::{Event, MacroEvent, TopicEvent};
#[cfg(feature = "broker")]
use macro_event_topics::MacroMessagesTopic;

use super::models::{Message, MessageParent, SimpleMention};
use channel_sender::ChannelSender;
use chrono::{DateTime, Utc};
#[cfg(feature = "broker")]
use macro_event_broker_core::access::EventAccess;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// An attachment persisted with a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageEventAttachment {
    /// Attachment row identifier.
    pub attachment_id: Uuid,
    /// Referenced entity type.
    pub entity_type: String,
    /// Referenced entity identifier.
    pub entity_id: String,
    /// Attachment creation timestamp.
    pub created_at: DateTime<Utc>,
}

impl From<&super::models::MessageAttachment> for MessageEventAttachment {
    fn from(attachment: &super::models::MessageAttachment) -> Self {
        Self {
            attachment_id: attachment.id,
            entity_type: attachment.entity_type.clone(),
            entity_id: attachment.entity_id.clone(),
            created_at: attachment.created_at,
        }
    }
}

/// A committed post, independent of the surface presenting the conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessagePostedMetadata {
    /// Entity that owns the message and determines access to it.
    pub parent: MessageParent,
    /// Posted message identifier.
    pub message_id: Uuid,
    /// Root identifier for a reply; absent for a new root.
    pub thread_id: Option<Uuid>,
    /// Stable identity of the conversation, shared by roots and replies.
    pub root_id: Uuid,
    /// Author, including bot principals.
    pub sender: ChannelSender<'static>,
    /// User whose invocation produced a bot response.
    pub triggered_by: Option<String>,
    /// Macro Markdown body.
    pub content: String,
    /// Explicit mentions recorded with the post.
    pub mentions: Vec<SimpleMention>,
    /// Persisted attachments available to authorized consumers.
    pub attachments: Vec<MessageEventAttachment>,
    /// Message creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Posted without notifying anyone (`PostMessageNotificationPolicy::Silent`).
    /// An agent's silent post is not news yet: a placeholder or a step on the
    /// way, whose finished reply arrives later as `completed_reply`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
}

impl MessagePostedMetadata {
    /// User authorizing this invocation, including a trusted bot's attribution.
    /// Autonomous bot posts have no invoking user and cannot start paid sessions.
    pub fn invoking_user(&self) -> Option<MacroUserIdStr<'static>> {
        self.sender.as_user().cloned().or_else(|| {
            MacroUserIdStr::parse_from_str(self.triggered_by.as_deref()?)
                .ok()
                .map(CowLike::into_owned)
        })
    }

    /// Build the event from the persisted message, never from client parent claims.
    pub fn from_message(message: &Message, mentions: Vec<SimpleMention>) -> Self {
        Self {
            parent: message.parent.clone(),
            message_id: message.id,
            thread_id: message.thread_id,
            root_id: message.root_id(),
            sender: message.sender_id.clone(),
            triggered_by: message.triggered_by.clone(),
            content: message.content.clone(),
            mentions,
            attachments: message
                .attachments
                .iter()
                .map(MessageEventAttachment::from)
                .collect(),
            created_at: message.created_at,
            silent: false,
        }
    }

    /// Stable identity of the conversation, shared by roots and replies.
    pub fn root_id(&self) -> Uuid {
        self.root_id
    }
}

/// One mentioned entity in a committed post; the full mention list travels on
/// the posted fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageMentionedMetadata {
    /// Entity that owns the message.
    pub parent: MessageParent,
    /// The id of the message carrying the mention.
    pub message_id: Uuid,
    /// Root identifier for a reply; absent for a root.
    pub thread_id: Option<Uuid>,
    /// Stable identity of the conversation.
    pub root_id: Uuid,
    /// Message author; may be a bot.
    pub sender: ChannelSender<'static>,
    /// User whose invocation produced a bot's post; absent for a person's
    /// post, an autonomous bot's, and facts published before it was added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggered_by: Option<String>,
    /// Macro Markdown body.
    pub content: String,
    /// The mentioned entity this fact is about (`user`, `bot`, `document`, …).
    pub mentioned: SimpleMention,
    /// Message creation timestamp.
    pub created_at: DateTime<Utc>,
}

/// A committed content edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessagePatchedMetadata {
    /// Completed bot answer, evaluated for agent triggers like a new post.
    /// Ordinary edits and streaming updates omit this; older producers remain
    /// compatible with the trigger consumer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_reply: Option<MessagePostedMetadata>,
    /// Entity that owns the message.
    pub parent: MessageParent,
    /// The id of the patched message.
    pub message_id: Uuid,
    /// Root identifier for a reply; absent for a root.
    pub thread_id: Option<Uuid>,
    /// Stable identity of the conversation.
    pub root_id: Uuid,
    /// Actor that patched the message.
    pub actor: ChannelSender<'static>,
    /// Macro Markdown body after the patch.
    pub content: String,
    /// Edit timestamp, when the patch marked the message edited.
    pub edited_at: Option<DateTime<Utc>>,
    /// Update timestamp reported by the repository.
    pub updated_at: DateTime<Utc>,
}

/// A committed message tombstone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageDeletedMetadata {
    /// Entity that owns the message.
    pub parent: MessageParent,
    /// The id of the deleted message.
    pub message_id: Uuid,
    /// Root identifier for a reply; absent for a root.
    pub thread_id: Option<Uuid>,
    /// Stable identity of the conversation.
    pub root_id: Uuid,
    /// Actor that deleted the message; not necessarily the author.
    pub actor: ChannelSender<'static>,
    /// Tombstone timestamp reported by the repository.
    pub deleted_at: Option<DateTime<Utc>>,
}

/// Attachments added to a message, on post or by a later edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageAttachmentCreatedMetadata {
    /// Entity that owns the message.
    pub parent: MessageParent,
    /// Message the attachments were added to.
    pub message_id: Uuid,
    /// Root identifier for a reply; absent for a root.
    pub thread_id: Option<Uuid>,
    /// Stable identity of the conversation.
    pub root_id: Uuid,
    /// Actor that added the attachments.
    pub actor: ChannelSender<'static>,
    /// User whose invocation produced a bot's attachments: the message's
    /// `triggered_by` when its own bot sender added them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggered_by: Option<String>,
    /// Attachments created by this mutation.
    pub attachments: Vec<MessageEventAttachment>,
}

/// Attachments removed from a message by an edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageAttachmentRemovedMetadata {
    /// Entity that owns the message.
    pub parent: MessageParent,
    /// Message the attachments were removed from.
    pub message_id: Uuid,
    /// Root identifier for a reply; absent for a root.
    pub thread_id: Option<Uuid>,
    /// Stable identity of the conversation.
    pub root_id: Uuid,
    /// Actor that removed the attachments.
    pub actor: ChannelSender<'static>,
    /// Attachments removed by this mutation.
    pub attachments: Vec<MessageEventAttachment>,
}

/// Lifecycle events for the common message service, one per committed fact.
/// Typing never reaches the topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(tag = "event_type", content = "metadata")]
#[cfg(feature = "broker")]
pub enum MessageTopicEvent {
    /// A user or bot posted a root or reply.
    #[serde(rename = "message.posted")]
    Posted(MessagePostedMetadata),
    /// A message's content was patched.
    #[serde(rename = "message.patched")]
    Patched(MessagePatchedMetadata),
    /// A message was tombstoned.
    #[serde(rename = "message.deleted")]
    Deleted(MessageDeletedMetadata),
    /// An entity (user, bot, document, …) was mentioned in a posted message.
    #[serde(rename = "message.mentioned")]
    Mentioned(MessageMentionedMetadata),
    /// Attachments were added to a message.
    #[serde(rename = "message.attachment_created")]
    AttachmentCreated(MessageAttachmentCreatedMetadata),
    /// Attachments were removed from a message.
    #[serde(rename = "message.attachment_removed")]
    AttachmentRemoved(MessageAttachmentRemovedMetadata),
    /// A user or bot added a reaction to a message.
    #[serde(rename = "message.reaction_added")]
    ReactionAdded(MessageReactionAddedMetadata),
    /// A user or bot removed their reaction from a message.
    #[serde(rename = "message.reaction_removed")]
    ReactionRemoved(MessageReactionRemovedMetadata),
}

#[cfg(feature = "broker")]
impl TopicEvent for MessageTopicEvent {
    type Topic = MacroMessagesTopic;
    const SCHEMA_VERSION: u8 = 1;
}

/// Message facts keyed by thread root to preserve conversation ordering.
#[derive(Debug, Clone)]
#[cfg(feature = "broker")]
pub struct MessageMacroEvent {
    key: String,
    event: Event<MessageTopicEvent>,
}

#[cfg(feature = "broker")]
impl MessageMacroEvent {
    fn new(root_id: Uuid, event: MessageTopicEvent) -> Self {
        Self {
            key: root_id.to_string(),
            event: Event::new(event),
        }
    }

    /// Wrap a persisted post for publication.
    pub fn posted(metadata: MessagePostedMetadata) -> Self {
        Self::new(metadata.root_id, MessageTopicEvent::Posted(metadata))
    }

    /// Wrap a persisted content edit for publication.
    pub fn patched(metadata: MessagePatchedMetadata) -> Self {
        Self::new(metadata.root_id, MessageTopicEvent::Patched(metadata))
    }

    /// Wrap a persisted tombstone for publication.
    pub fn deleted(metadata: MessageDeletedMetadata) -> Self {
        Self::new(metadata.root_id, MessageTopicEvent::Deleted(metadata))
    }

    /// Wrap one mentioned entity for publication.
    pub fn mentioned(metadata: MessageMentionedMetadata) -> Self {
        Self::new(metadata.root_id, MessageTopicEvent::Mentioned(metadata))
    }

    /// Wrap added attachments for publication.
    pub fn attachment_created(metadata: MessageAttachmentCreatedMetadata) -> Self {
        Self::new(
            metadata.root_id,
            MessageTopicEvent::AttachmentCreated(metadata),
        )
    }

    /// Wrap removed attachments for publication.
    pub fn attachment_removed(metadata: MessageAttachmentRemovedMetadata) -> Self {
        Self::new(
            metadata.root_id,
            MessageTopicEvent::AttachmentRemoved(metadata),
        )
    }

    /// Wrap an added reaction for publication.
    pub fn reaction_added(metadata: MessageReactionAddedMetadata) -> Self {
        Self::new(metadata.root_id, MessageTopicEvent::ReactionAdded(metadata))
    }

    /// Wrap a removed reaction for publication.
    pub fn reaction_removed(metadata: MessageReactionRemovedMetadata) -> Self {
        Self::new(
            metadata.root_id,
            MessageTopicEvent::ReactionRemoved(metadata),
        )
    }
}

#[cfg(feature = "broker")]
impl MacroEvent for MessageMacroEvent {
    type EventPayload = MessageTopicEvent;
    fn key(&self) -> &str {
        &self.key
    }
    fn event(&self) -> &Event<Self::EventPayload> {
        &self.event
    }
    fn from_event(key: String, event: Event<Self::EventPayload>) -> Self {
        Self { key, event }
    }
}

/// A reaction added to a message. Re-adding a reaction the user already has
/// changes nothing and publishes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageReactionAddedMetadata {
    /// Entity that owns the message.
    pub parent: MessageParent,
    /// Message the reaction was added to.
    pub message_id: Uuid,
    /// Root identifier for a reply; absent for a root.
    pub thread_id: Option<Uuid>,
    /// Stable identity of the conversation.
    pub root_id: Uuid,
    /// User or bot that reacted.
    pub actor: ChannelSender<'static>,
    /// Emoji as the reactor sent it.
    pub emoji: String,
    /// When the reaction was published, just after it committed.
    pub added_at: DateTime<Utc>,
}

/// A reaction removed from a message by the user who added it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MessageReactionRemovedMetadata {
    /// Entity that owns the message.
    pub parent: MessageParent,
    /// Message the reaction was removed from.
    pub message_id: Uuid,
    /// Root identifier for a reply; absent for a root.
    pub thread_id: Option<Uuid>,
    /// Stable identity of the conversation.
    pub root_id: Uuid,
    /// User or bot whose reaction was removed.
    pub actor: ChannelSender<'static>,
    /// Emoji as the reactor sent it.
    pub emoji: String,
    /// When the removal was published, just after it committed.
    pub removed_at: DateTime<Utc>,
}

#[cfg(feature = "broker")]
impl EventAccess for MessageTopicEvent {
    type PublicPayload = Self;

    fn access(
        &self,
    ) -> Result<
        macro_event_broker_core::access::Access<'_, Self::PublicPayload>,
        macro_event_broker_core::access::AccessError,
    > {
        use macro_event_broker_core::access::{Access, Audience, EntityRef, PublicEvent, Stage};
        use std::borrow::Cow;

        // The entity is the message's parent: access and `ids` filters are by
        // the channel or document that owns the conversation.
        let (name, parent) = match self {
            Self::Posted(metadata) => ("message.posted", &metadata.parent),
            Self::Patched(metadata) => ("message.patched", &metadata.parent),
            Self::Deleted(metadata) => ("message.deleted", &metadata.parent),
            Self::Mentioned(metadata) => ("message.mentioned", &metadata.parent),
            Self::AttachmentCreated(metadata) => ("message.attachment_created", &metadata.parent),
            Self::AttachmentRemoved(metadata) => ("message.attachment_removed", &metadata.parent),
            Self::ReactionAdded(metadata) => ("message.reaction_added", &metadata.parent),
            Self::ReactionRemoved(metadata) => ("message.reaction_removed", &metadata.parent),
        };
        let entity_id = parent.entity_id();
        Ok(Access::Public(PublicEvent {
            name,
            entity: EntityRef::new(parent.access_entity_type(), entity_id.clone()),
            audience: Audience::Entity {
                entity_type: parent.access_entity_type(),
                entity_id,
            },
            stage: Stage::Stable,
            payload: Cow::Borrowed(self),
        }))
    }
}

/// Events on the channel timeline topic (`macro.channel_timeline`), the
/// per-viewer fan-out behind the `channelTimelineUpdates` subscription.
#[cfg(feature = "broker")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
pub enum ChannelTimelineTopicEvent {
    /// A committed channel change, hydrated and addressed to its participants.
    #[serde(rename = "channel_timeline.updated")]
    Updated(super::timeline_updates::AddressedChannelTimelineUpdate),
}

#[cfg(feature = "broker")]
impl TopicEvent for ChannelTimelineTopicEvent {
    type Topic = macro_event_topics::MacroChannelTimelineTopic;
    const SCHEMA_VERSION: u8 = 1;
}

#[cfg(feature = "broker")]
impl EventAccess for ChannelTimelineTopicEvent {
    type PublicPayload = macro_event_broker_core::access::Unexposed;

    fn access(
        &self,
    ) -> Result<
        macro_event_broker_core::access::Access<'_, Self::PublicPayload>,
        macro_event_broker_core::access::AccessError,
    > {
        use macro_event_broker_core::access::Access;

        Ok(match self {
            Self::Updated(_) => Access::Internal {
                reason: "per-viewer channel timeline fan-out for GraphQL subscriptions, \
                         projected from committed channel changes",
            },
        })
    }
}

/// A channel timeline event keyed by channel, so one channel's updates share
/// a partition and arrive in publication order.
#[cfg(feature = "broker")]
#[derive(Debug, Clone)]
pub struct ChannelTimelineMacroEvent {
    key: String,
    event: Event<ChannelTimelineTopicEvent>,
}

#[cfg(feature = "broker")]
impl ChannelTimelineMacroEvent {
    /// Wrap an addressed update for publication.
    pub fn updated(update: super::timeline_updates::AddressedChannelTimelineUpdate) -> Self {
        Self {
            key: update.update.channel_id.to_string(),
            event: Event::new(ChannelTimelineTopicEvent::Updated(update)),
        }
    }

    /// The topic event this envelope carries.
    pub fn into_topic_event(self) -> ChannelTimelineTopicEvent {
        self.event.event
    }
}

#[cfg(feature = "broker")]
impl MacroEvent for ChannelTimelineMacroEvent {
    type EventPayload = ChannelTimelineTopicEvent;
    fn key(&self) -> &str {
        &self.key
    }
    fn event(&self) -> &Event<Self::EventPayload> {
        &self.event
    }
    fn from_event(key: String, event: Event<Self::EventPayload>) -> Self {
        Self { key, event }
    }
}
