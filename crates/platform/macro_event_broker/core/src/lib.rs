#![deny(missing_docs)]
//! Typed event envelopes, broker ports, and publication/consumer services.
//!
//! Kafka transports and runtime spawners live in the outbound adapter crate.

/// Domain models: per-topic event traits, [`Event`](models::Event), [`MacroEvent`](models::MacroEvent), and error types.
pub mod models;

/// Port traits: the inbound and outbound boundaries of the broker.
pub mod ports;

/// Service orchestration for producing and consuming typed events.
pub mod service;

pub use agent_attribution::AgentVerb;
/// The access contract every [`TopicEvent`] implements
/// ([`EventAccess`](event_access::EventAccess)) and its vocabulary,
/// re-exported so producers need no extra dependency.
pub use event_access as access;
pub use macro_event_topics::{
    MacroChannelsTopic, MacroDocumentsTopic, MacroEmailTopic, MacroExampleTopic,
    MacroProjectsTopic, Topic,
};
pub use models::{Event, EventBrokerError, MacroEvent, MessageWrapper, TopicEvent};
pub use ports::{
    EventConsumer, EventPublisher, MacroEventBroker, MacroEventCollection, MessageParts, Spawner,
};
pub use service::{MacroEventBrokerService, MacroEventConsumerService, NoopMacroEventBroker};
#[doc(hidden)]
pub use uuid::Uuid as EventUuid;
