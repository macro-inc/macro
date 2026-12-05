//! Inbound adapters: the SSE router and the live stream consumer.

/// The process' ungrouped Kafka consumer feeding live streams.
#[cfg(feature = "consumer")]
pub mod stream_consumer;
/// The SSE and catalog routes.
#[cfg(feature = "inbound")]
pub mod stream_router;
