#![deny(missing_docs)]
//! Part of `webhook`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters: HTTP handlers, the Kafka event consumer, and queue worker.

pub mod axum_router;

/// Internal routes the MCP server subscribes and unsubscribes through.
pub mod mcp_router;

#[cfg(feature = "consumer")]
pub mod kafka_consumer;

#[cfg(feature = "worker")]
pub mod worker;

#[cfg(feature = "consumer")]
/// Broker topics carrying public events.
pub mod topics;
