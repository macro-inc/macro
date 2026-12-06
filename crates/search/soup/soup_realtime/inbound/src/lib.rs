#![deny(missing_docs)]
//! Kafka consumers that drive Soup realtime updates and deliver
//! recipient-targeted patches to local subscribers.
//!
//! It starts no tasks itself; the composition root calls
//! [`kafka_consumer::run_entity_update_consumer`].

/// Kafka consumer for events that change Soup items.
pub mod kafka_consumer;
/// Independent Kafka consumer for recipient-targeted Soup messages.
#[cfg(feature = "consumer")]
pub mod soup_consumer;
