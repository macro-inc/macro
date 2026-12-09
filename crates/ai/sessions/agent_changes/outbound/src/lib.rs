#![deny(missing_docs)]
//! Part of `agent_changes`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Adapters implementing the changes ports for external systems.

/// The summary row in Postgres.
pub mod postgres;
/// Patch blobs in S3.
pub mod s3;
