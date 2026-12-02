//! Outbound adapters used by realtime Soup services.

/// Current entity-access expansion adapter.
#[cfg(feature = "outbound")]
pub mod entity_access;
/// Kafka-backed realtime Soup publisher adapter.
#[cfg(feature = "outbound")]
pub mod kafka_publisher;
/// Independent Kafka consumer for recipient-targeted Soup messages.
#[cfg(feature = "consumer")]
pub mod soup_consumer;

/// Session dependencies for PR updates.
#[cfg(feature = "outbound")]
pub mod agent_sessions;

/// Task project lookup used by the task progress event consumer.
#[cfg(feature = "consumer")]
pub mod task_initiatives;
