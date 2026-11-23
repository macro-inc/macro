#![deny(missing_docs)]
//! Part of `foreign_entity`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for foreign entity persistence.

/// PostgreSQL repository implementation for foreign entity persistence.
pub mod pg_foreign_entity_repo;
