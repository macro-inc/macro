//! Initiative lifecycle facts carried by the shared event broker.

use std::{future::Future, pin::Pin};

use activity::{Actor, Attribution};
use chrono::{DateTime, Utc};
use macro_event_broker::{Event, MacroEvent, TopicEvent};
use macro_event_topics::MacroInitiativesTopic;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

use super::models::{InitiativeError, InitiativeId};

/// Actor and optional delegating user retained on a committed mutation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitiativeEventActor {
    /// Principal mechanically responsible for the mutation.
    pub actor: Actor<'static>,
    /// User who delegated the mutation to the actor, when any.
    pub on_behalf_of: Option<MacroUserIdStr<'static>>,
}

impl From<Attribution> for InitiativeEventActor {
    fn from(attribution: Attribution) -> Self {
        Self {
            actor: attribution.actor(),
            on_behalf_of: attribution.on_behalf_of(),
        }
    }
}

/// Attributed lifecycle event for one initiative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitiativeChange {
    /// Initiative that changed.
    pub initiative_id: InitiativeId,
    /// Actor, absent for unattributable internal operations.
    pub attribution: Option<InitiativeEventActor>,
    /// Time reported by the committed operation.
    pub occurred_at: DateTime<Utc>,
    /// Users whose access the change ended: removed members and people an
    /// unshare left out, read before and after it. Empty for every change
    /// that cannot narrow access, and on events published before it existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost_access: Vec<MacroUserIdStr<'static>>,
    /// Backing Drive folder id (`"Project".id`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<uuid::Uuid>,
    /// Immediate parent Drive folder id after the change, when nested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_folder_id: Option<uuid::Uuid>,
    /// Immediate parent Drive folder id before a move, when the parent changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_parent_folder_id: Option<uuid::Uuid>,
}

/// Events owned by initiatives. Property changes use the property domain's topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
pub enum InitiativeTopicEvent {
    /// A project was created.
    #[serde(rename = "initiative.created")]
    Created(InitiativeChange),
    /// A project name, sharing policy, or collaborators changed.
    #[serde(rename = "initiative.updated")]
    Updated(InitiativeChange),
    /// Icon or color metadata changed without affecting content recency.
    #[serde(rename = "initiative.appearance_changed")]
    AppearanceChanged {
        /// Attribution and occurrence of the edit.
        change: InitiativeChange,
        /// Previous and saved appearance.
        appearance: activity::AppearanceChange,
    },
    /// An initiative was permanently deleted and its history must be removed.
    #[serde(rename = "initiative.purged")]
    Purged {
        /// Deleted initiative.
        initiative_id: InitiativeId,
        /// Backing Drive folder deleted alongside the initiative, when one existed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder_id: Option<uuid::Uuid>,
        /// Parent Drive folder that contained the backing folder, when nested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_folder_id: Option<uuid::Uuid>,
    },
}

impl TopicEvent for InitiativeTopicEvent {
    type Topic = MacroInitiativesTopic;
    const SCHEMA_VERSION: u8 = 1;
}

/// Broker envelope keyed by the initiative that initiated the operation.
pub struct InitiativeMacroEvent {
    key: String,
    event: Event<InitiativeTopicEvent>,
}

impl InitiativeMacroEvent {
    /// Mint one stable event envelope; broker retries reuse its event id.
    pub fn new(id: InitiativeId, event: InitiativeTopicEvent) -> Self {
        Self {
            key: id.to_string(),
            event: Event::new(event),
        }
    }
}

impl MacroEvent for InitiativeMacroEvent {
    type EventPayload = InitiativeTopicEvent;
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

/// Publication boundary called only after the initiative mutation has committed.
pub trait InitiativeEventPublisher: Send + Sync + 'static {
    /// Publish an envelope without changing its stable event identifier.
    fn publish(
        &self,
        event: InitiativeMacroEvent,
    ) -> Pin<Box<dyn Future<Output = Result<(), InitiativeError>> + Send + '_>>;
}

/// Convert a verified receipt into direct or delegated attribution.
#[cfg(feature = "ports")]
pub fn receipt_attribution<T: entity_access::domain::models::RequiredPermission>(
    receipt: &entity_access::domain::models::EntityAccessReceipt<T>,
) -> Option<InitiativeEventActor> {
    use entity_access::domain::models::EntityAccessAuth;
    match receipt.auth() {
        EntityAccessAuth::Authenticated(user) => Some(InitiativeEventActor {
            actor: Actor::new_from_user(user.clone()),
            on_behalf_of: None,
        }),
        EntityAccessAuth::Bot(bot) => Some(InitiativeEventActor {
            actor: Actor::new_from_bot(bot.bot_id()),
            on_behalf_of: bot.scope().acting_user_id().cloned(),
        }),
        EntityAccessAuth::Internal | EntityAccessAuth::Unauthenticated => None,
    }
}
