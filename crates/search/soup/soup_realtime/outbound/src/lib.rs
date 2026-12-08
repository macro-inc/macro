#![deny(missing_docs)]
//! Outbound adapters for realtime Soup: the Kafka patch publisher, current
//! entity-access expansion, and agent-session lookups.

/// Current entity-access expansion adapter.
pub mod entity_access;
/// Kafka-backed realtime Soup publisher adapter.
pub mod kafka_publisher;

/// Session dependencies for PR updates.
pub mod agent_sessions;

/// Task dependency neighbors through the properties read model.
pub mod task_dependency_neighbors;
