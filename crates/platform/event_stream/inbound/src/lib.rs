#![deny(missing_docs)]
//! Inbound adapters: the SSE router and the live stream consumer.

/// The process' ungrouped Kafka consumer feeding live streams.
pub mod stream_consumer;
/// The SSE and catalog routes.
pub mod stream_router;
