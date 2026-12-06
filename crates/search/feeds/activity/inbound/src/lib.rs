#![deny(missing_docs)]
//! Part of `activity`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters.

#[cfg(all(feature = "consumer", feature = "realtime"))]
pub mod activity_topic_consumer;
pub mod axum_router;
#[cfg(feature = "consumer")]
pub mod kafka_consumer;
