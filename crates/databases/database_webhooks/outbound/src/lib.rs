#![deny(missing_docs)]
// The end-to-end test's future, over the real databases service, is deep.
#![cfg_attr(test, recursion_limit = "256")]
//! Part of `database_webhooks`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Driven adapters: Postgres for webhooks, and the databases service for
//! their tables.

pub mod databases_tables;
pub mod pg_webhooks_repo;

#[cfg(feature = "postgres")]
pub mod wiring;
