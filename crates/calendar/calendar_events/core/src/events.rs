//! Kafka event models for the `macro.calendar` topic.

#[cfg(test)]
mod test;

use macro_event_broker_core::access::EventAccess;
use macro_event_broker_core::{Event, MacroEvent, TopicEvent};
use macro_event_topics::MacroCalendarTopic;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Metadata carried by every single-event calendar topic event.
///
/// The same shape for all three event-level variants: the variant says what
/// happened, and the owner lets a consumer route or filter without a database
/// read. Everything else about the event is re-read from the row — except on
/// [`CalendarTopicEvent::Deleted`], where there is no row left to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEventMetadata {
    /// The event entity this change concerns.
    pub event_id: Uuid,
    /// Owner of this per-user event projection.
    pub owner_id: String,
}

/// Metadata for [`CalendarTopicEvent::LinkDisconnected`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarLinkDisconnectedMetadata {
    /// The inbox whose calendar projection was removed.
    pub email_link_id: Uuid,
}

/// Calendar events published to [`MacroCalendarTopic`].
///
/// The variants report what happened to the canonical `calendar_events` row,
/// not what a caller asked for: an idempotent re-create that lands on the
/// upsert's conflict path is an [`Updated`](CalendarTopicEvent::Updated), and
/// deleting one source of a multi-source event is too, because the row
/// survives on its next-best source.
///
/// A write that changes nothing publishes no event at all, so a full provider
/// snapshot re-observing thousands of unchanged events stays quiet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalendarTopicEvent {
    /// The event row was inserted.
    #[serde(rename = "calendar_event.created")]
    Created(CalendarEventMetadata),
    /// The event row was rewritten in place.
    #[serde(rename = "calendar_event.updated")]
    Updated(CalendarEventMetadata),
    /// The event row is gone: its last remaining source was retired.
    /// Consumers cannot re-read it, so this is the only signal that the
    /// entity existed and no longer does.
    #[serde(rename = "calendar_event.deleted")]
    Deleted(CalendarEventMetadata),
    /// Every calendar event on `email_link_id` was removed in bulk because the
    /// inbox's calendar was disconnected or lost its calendar grant. Internal
    /// consumers reclaim the link's indexed documents as one background job
    /// instead of one message per event.
    #[serde(rename = "calendar.link_disconnected")]
    LinkDisconnected(CalendarLinkDisconnectedMetadata),
}

impl CalendarTopicEvent {
    /// Partition key for this change: the event entity id for single-event
    /// changes, or the inbox link id for link-wide calendar disconnects.
    pub fn partition_key(&self) -> Uuid {
        match self {
            Self::Created(metadata) | Self::Updated(metadata) | Self::Deleted(metadata) => {
                metadata.event_id
            }
            Self::LinkDisconnected(metadata) => metadata.email_link_id,
        }
    }

    /// Single-event metadata, or `None` for link-scoped lifecycle events.
    pub fn event_metadata(&self) -> Option<&CalendarEventMetadata> {
        match self {
            Self::Created(metadata) | Self::Updated(metadata) | Self::Deleted(metadata) => {
                Some(metadata)
            }
            Self::LinkDisconnected(_) => None,
        }
    }
}

impl TopicEvent for CalendarTopicEvent {
    type Topic = MacroCalendarTopic;

    const SCHEMA_VERSION: u8 = 1;
}

impl EventAccess for CalendarTopicEvent {
    type PublicPayload = CalendarPublicEvent;

    fn access(
        &self,
    ) -> Result<
        macro_event_broker_core::access::Access<'_, Self::PublicPayload>,
        macro_event_broker_core::access::AccessError,
    > {
        use macro_event_broker_core::access::{
            Access, Audience, EntityRef, EntityType, PublicEvent, Stage, parse_user_id,
        };
        use std::borrow::Cow;

        let (metadata, name, make_payload): (
            &CalendarEventMetadata,
            &'static str,
            fn(CalendarEventChange) -> CalendarPublicEvent,
        ) = match self {
            Self::Created(metadata) => (
                metadata,
                "calendar_event.created",
                CalendarPublicEvent::Created,
            ),
            Self::Updated(metadata) => (
                metadata,
                "calendar_event.updated",
                CalendarPublicEvent::Updated,
            ),
            Self::Deleted(metadata) => (
                metadata,
                "calendar_event.deleted",
                CalendarPublicEvent::Deleted,
            ),
            Self::LinkDisconnected(_) => {
                return Ok(Access::Internal {
                    reason: "internal search-index purge for a disconnected calendar link",
                });
            }
        };
        let payload = make_payload(CalendarEventChange {
            event_id: metadata.event_id,
        });
        // A calendar is personal data: only its owner, never their teams.
        Ok(Access::Public(PublicEvent {
            name,
            entity: EntityRef::new(EntityType::CalendarEvent, metadata.event_id.to_string()),
            audience: Audience::Recipient {
                user_id: parse_user_id(&metadata.owner_id)?,
            },
            stage: Stage::Preview,
            payload: Cow::Owned(payload),
        }))
    }
}

/// The public projection of a [`CalendarTopicEvent`], delivered only to the
/// calendar's owner. Clients read the event back through the API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(tag = "event_type", content = "metadata")]
pub enum CalendarPublicEvent {
    /// A calendar event was created.
    #[serde(rename = "calendar_event.created")]
    Created(CalendarEventChange),
    /// A calendar event was updated.
    #[serde(rename = "calendar_event.updated")]
    Updated(CalendarEventChange),
    /// A calendar event was deleted.
    #[serde(rename = "calendar_event.deleted")]
    Deleted(CalendarEventChange),
}

/// Public body of every calendar event: which event changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct CalendarEventChange {
    /// The calendar event.
    pub event_id: Uuid,
}

/// Publishable event for [`MacroCalendarTopic`], keyed by the event entity id
/// (or `email_link_id` for link-scoped events).
///
/// Keying by entity or link id keeps every change to that resource on one
/// partition, so a consumer sharding by key applies them in order.
pub struct CalendarMacroEvent {
    key: String,
    event: Event<CalendarTopicEvent>,
}

impl CalendarMacroEvent {
    /// Builds an event for one change, keyed by its partition key (event id
    /// for single-event changes, link id for link disconnects).
    pub fn for_change(event: CalendarTopicEvent) -> Self {
        let key = event.partition_key().to_string();
        Self::new(key, event)
    }

    /// Builds an event from a topic-specific calendar event.
    pub fn new(key: impl Into<String>, event: CalendarTopicEvent) -> Self {
        Self::with_event(key, Event::new(event))
    }

    /// Builds an event from a pre-built envelope.
    pub fn with_event(key: impl Into<String>, event: Event<CalendarTopicEvent>) -> Self {
        Self {
            key: key.into(),
            event,
        }
    }
}

impl MacroEvent for CalendarMacroEvent {
    type EventPayload = CalendarTopicEvent;

    fn key(&self) -> &str {
        &self.key
    }

    fn event(&self) -> &Event<Self::EventPayload> {
        &self.event
    }

    fn from_event(key: String, event: Event<Self::EventPayload>) -> Self {
        Self::with_event(key, event)
    }
}
