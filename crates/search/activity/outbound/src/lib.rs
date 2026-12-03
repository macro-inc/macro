#![deny(missing_docs)]
//! Part of `activity`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters.

#[cfg(all(feature = "consumer", feature = "realtime"))]
pub mod activity_topic_consumer;
#[cfg(feature = "consumer")]
pub mod kafka_activity_realtime;
pub mod pg_activity_repo;

pub mod entity_access_audience;
