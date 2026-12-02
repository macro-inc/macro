#![deny(missing_docs)]
//! Part of `task_dedup`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for task duplicate detection.

pub mod cohere;
pub mod connection_gateway;
pub mod judge;
pub mod postgres;
