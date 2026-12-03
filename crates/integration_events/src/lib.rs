#![deny(missing_docs)]
//! Kafka event models for the `macro.integrations` topic: how a user's
//! connect of an app or server finished, keyed by that user. Events are
//! hints for the user's open apps, never grants.

#[cfg(test)]
mod test;

use macro_event_broker::{Event, MacroEvent, TopicEvent};
use macro_event_topics::MacroIntegrationsTopic;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

/// How a connect finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectOutcome {
    /// The connection is recorded and counts for the user.
    Connected,
    /// The flow ended without a usable connection (an exchange or a record
    /// failed, or the vendor reported an error).
    Failed,
    /// The user or the vendor declined the authorization.
    Rejected,
}

/// Metadata for [`IntegrationTopicEvent::ConnectFinished`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectFinishedMetadata {
    /// Whose connect it was; only their open apps hear of it.
    pub user_id: MacroUserIdStr<'static>,
    /// The app or server, as the `/connectors` key string (`app/slack`).
    pub connector_key: String,
    /// How it finished.
    pub outcome: ConnectOutcome,
    /// A short machine code for a failure or rejection (`access_denied`),
    /// never vendor text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Events that can be published to [`MacroIntegrationsTopic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
pub enum IntegrationTopicEvent {
    /// A user's connect of an app or server finished.
    #[serde(rename = "integration.connect_finished")]
    ConnectFinished(ConnectFinishedMetadata),
}

impl TopicEvent for IntegrationTopicEvent {
    type Topic = MacroIntegrationsTopic;

    const SCHEMA_VERSION: u8 = 1;
}

/// Publishable event for [`MacroIntegrationsTopic`], keyed by the user.
pub struct IntegrationMacroEvent {
    key: String,
    event: Event<IntegrationTopicEvent>,
}

impl IntegrationMacroEvent {
    /// A connect that finished, keyed by its user.
    pub fn connect_finished(metadata: ConnectFinishedMetadata) -> Self {
        let key = metadata.user_id.as_ref().to_string();
        Self::with_event(
            key,
            Event::new(IntegrationTopicEvent::ConnectFinished(metadata)),
        )
    }

    /// Build an event from a pre-built envelope.
    pub fn with_event(key: impl Into<String>, event: Event<IntegrationTopicEvent>) -> Self {
        Self {
            key: key.into(),
            event,
        }
    }
}

impl MacroEvent for IntegrationMacroEvent {
    type EventPayload = IntegrationTopicEvent;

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
