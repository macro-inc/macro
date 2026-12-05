use macro_event_broker_core::access::EventAccess;
use macro_event_broker_core::{
    Event, EventBrokerError, EventPublisher, GlobalSpawner, MacroEvent, MacroEventBroker,
    MacroEventBrokerService, TopicEvent,
};
use macro_event_topics::{MacroExampleTopic, Topic};
use serde::{Deserialize, Serialize};
use {
    macro_event_broker_core::Event, macro_event_broker_core::EventBrokerError,
    macro_event_broker_core::EventPublisher, macro_event_broker_core::MacroEvent,
    macro_event_broker_core::MacroEventBroker, macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_core::TopicEvent, macro_event_broker_outbound::spawner::GlobalSpawner,
};

/// Publisher used by the example. Real services should use the Kafka adapter.
pub struct ExampleEventPublisher;

impl EventPublisher for ExampleEventPublisher {
    async fn publish<T: Topic>(
        &self,
        key: &str,
        event_type: Option<&str>,
        payload: &[u8],
    ) -> Result<(), EventBrokerError> {
        println!(
            "publishing topic={} key={} event_type={} payload={}",
            T::TOPIC_STR,
            key,
            event_type.unwrap_or("unknown"),
            String::from_utf8_lossy(payload)
        );
        Ok(())
    }
}

/// Metadata for [`ExampleTopicEvent::Created`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleCreatedMetadata {
    /// Human-readable name for the example event.
    pub name: String,
    /// Example count value.
    pub count: u32,
}

/// Metadata for [`ExampleTopicEvent::Updated`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleUpdatedMetadata {
    /// Updated count value.
    pub count: String,
}

/// Events that can be published to [`MacroExampleTopic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "metadata")]
pub enum ExampleTopicEvent {
    /// Example creation event.
    #[serde(rename = "example.created")]
    Created(ExampleCreatedMetadata),
    /// Example update event.
    #[serde(rename = "example.updated")]
    Updated(ExampleUpdatedMetadata),
}

impl TopicEvent for ExampleTopicEvent {
    type Topic = MacroExampleTopic;

    const SCHEMA_VERSION: u8 = 1;
}

impl EventAccess for ExampleTopicEvent {
    type PublicPayload = macro_event_broker_core::access::Unexposed;

    fn access(
        &self,
    ) -> Result<
        macro_event_broker_core::access::Access<'_, Self::PublicPayload>,
        macro_event_broker_core::access::AccessError,
    > {
        Ok(macro_event_broker_core::access::Access::Internal {
            reason: "broker example topic",
        })
    }
}

/// Publishable event for [`MacroExampleTopic`].
pub struct ExampleMacroEvent {
    key: String,
    event: Event<ExampleTopicEvent>,
}

impl ExampleMacroEvent {
    /// Build a created event.
    pub fn created(key: impl Into<String>, metadata: ExampleCreatedMetadata) -> Self {
        Self::new(key, ExampleTopicEvent::Created(metadata))
    }

    /// Build an updated event.
    pub fn updated(key: impl Into<String>, metadata: ExampleUpdatedMetadata) -> Self {
        Self::new(key, ExampleTopicEvent::Updated(metadata))
    }

    /// Build an event from a topic-specific event variant.
    pub fn new(key: impl Into<String>, event: ExampleTopicEvent) -> Self {
        Self::with_event(key, Event::new(event))
    }

    /// Build an event from a pre-built envelope.
    pub fn with_event(key: impl Into<String>, event: Event<ExampleTopicEvent>) -> Self {
        Self {
            key: key.into(),
            event,
        }
    }
}

impl MacroEvent for ExampleMacroEvent {
    type EventPayload = ExampleTopicEvent;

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

/// Consumer-specific event enum for a consumer that subscribes to `macro.example`.
pub enum ExampleConsumerEvent {
    /// Event received on [`MacroExampleTopic`].
    Example(ExampleMacroEvent),
}

impl ExampleConsumerEvent {
    /// Decode one Kafka message into this consumer's event enum.
    pub fn decode(topic: &str, key: &str, payload: &[u8]) -> Result<Self, EventBrokerError> {
        match topic {
            topic if topic == MacroExampleTopic::TOPIC_STR => {
                Ok(Self::Example(ExampleMacroEvent::decode(key, payload)?))
            }
            unknown => Err(EventBrokerError::UnknownTopic(unknown.to_string())),
        }
    }
}

#[tokio::main]
pub async fn main() -> Result<(), EventBrokerError> {
    let service = MacroEventBrokerService::new(ExampleEventPublisher, GlobalSpawner);
    let event = ExampleMacroEvent::created(
        "example-123",
        ExampleCreatedMetadata {
            name: "hello".to_string(),
            count: 7,
        },
    );

    service
        .send_event(&event)?
        .await
        .expect("event publish task should complete")?;

    Ok(())
}
