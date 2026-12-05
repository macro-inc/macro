#![deny(missing_docs)]
//! Part of `task_date_firings`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! The Kafka consumer that keeps the schedule and the loop that sweeps it.

pub mod kafka_consumer;
pub mod sweeper;
