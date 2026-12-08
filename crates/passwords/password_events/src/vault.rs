//! Events for the `macro.password_vault` topic: id-only hints that a team
//! vault's metadata changed, keyed by vault. Live readers re-read the ids as
//! themselves; an event grants nothing and never carries names or values.

use macro_event_broker_core::{Event, MacroEvent, TopicEvent};
use macro_event_topics::MacroPasswordVaultTopic;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Most ids one event carries; a larger change is split across events.
pub const MAX_IDS_PER_EVENT: usize = 500;

/// Metadata for [`PasswordVaultTopicEvent::ItemsChanged`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemsChangedMetadata {
    /// The vault; a team vault's id is its team's id.
    pub vault_id: Uuid,
    /// Items created, changed, deleted or reshared.
    pub item_ids: Vec<Uuid>,
}

/// Metadata for [`PasswordVaultTopicEvent::FoldersChanged`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoldersChangedMetadata {
    /// The vault; a team vault's id is its team's id.
    pub vault_id: Uuid,
    /// Folders created, renamed, moved or deleted.
    pub folder_ids: Vec<Uuid>,
}

/// Metadata for [`PasswordVaultTopicEvent::AgentAccessChanged`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAccessChangedMetadata {
    /// The vault; a team vault's id is its team's id.
    pub vault_id: Uuid,
    /// The item whose agent access changed.
    pub item_id: Uuid,
    /// The request concerned, when there is one.
    pub request_id: Option<Uuid>,
}

/// Events that can be published to [`MacroPasswordVaultTopic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
pub enum PasswordVaultTopicEvent {
    /// Items changed.
    #[serde(rename = "password_vault.items.changed")]
    ItemsChanged(ItemsChangedMetadata),
    /// Folders changed.
    #[serde(rename = "password_vault.folders.changed")]
    FoldersChanged(FoldersChangedMetadata),
    /// An agent's request for, or access to, an item changed.
    #[serde(rename = "password_vault.agent_access.changed")]
    AgentAccessChanged(AgentAccessChangedMetadata),
}

impl PasswordVaultTopicEvent {
    /// The vault the event is about.
    pub fn vault_id(&self) -> Uuid {
        match self {
            Self::ItemsChanged(metadata) => metadata.vault_id,
            Self::FoldersChanged(metadata) => metadata.vault_id,
            Self::AgentAccessChanged(metadata) => metadata.vault_id,
        }
    }
}

impl TopicEvent for PasswordVaultTopicEvent {
    type Topic = MacroPasswordVaultTopic;

    const SCHEMA_VERSION: u8 = 1;
}

/// Publishable event for [`MacroPasswordVaultTopic`], keyed by vault id so one
/// vault's hints stay in order.
pub struct PasswordVaultMacroEvent {
    key: String,
    event: Event<PasswordVaultTopicEvent>,
}

impl PasswordVaultMacroEvent {
    /// Wrap a hint in a fresh envelope keyed by its vault.
    pub fn new(payload: PasswordVaultTopicEvent) -> Self {
        Self {
            key: payload.vault_id().to_string(),
            event: Event::new(payload),
        }
    }
}

impl MacroEvent for PasswordVaultMacroEvent {
    type EventPayload = PasswordVaultTopicEvent;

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
