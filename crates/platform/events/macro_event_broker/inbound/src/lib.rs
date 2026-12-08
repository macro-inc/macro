#![deny(missing_docs)]
//! Kafka consumer adapters for Macro events.

/// Kafka adapter implementing the [event consumer port](macro_event_broker_core::ports::EventConsumer).
pub mod kafka_event_consumer;
pub mod message;
pub use message::KafkaMessage;
