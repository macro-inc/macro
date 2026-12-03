#![deny(missing_docs)]
//! Part of `activity`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters.

#[cfg(feature = "consumer")]
pub mod kafka_activity_realtime;
pub mod pg_activity_repo;

pub mod entity_access_audience;
