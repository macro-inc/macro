#![deny(missing_docs)]
//! Part of `macro_event_broker`: the outbound adapters behind the core's ports: storage, queues and external clients.

pub mod message;
pub use message::KafkaMessage;

/// Kafka adapter implementing the [`EventConsumer`](macro_event_broker_core::ports::EventConsumer) port.
#[cfg(feature = "outbound")]
pub mod kafka_event_consumer;
/// Kafka adapter implementing the [`EventPublisher`](macro_event_broker_core::ports::EventPublisher) port.
#[cfg(feature = "outbound")]
pub mod kafka_event_publisher;
/// Tokio adapters implementing the [`Spawner`](macro_event_broker_core::ports::Spawner) port.
#[cfg(feature = "outbound")]
pub mod spawner;
