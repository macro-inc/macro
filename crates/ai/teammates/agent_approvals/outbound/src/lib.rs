#![deny(missing_docs)]
//! Agent approvals: Postgres storage and Kafka publishing.

/// Kafka publishing.
pub mod broker;
/// Postgres storage.
pub mod postgres;
