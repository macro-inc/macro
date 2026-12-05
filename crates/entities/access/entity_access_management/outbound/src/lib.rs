#![deny(missing_docs)]
//! Part of `entity_access_management`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for entity access management.
//!
//! These modules contain concrete implementations of the domain ports.

mod pg_repo;

pub use pg_repo::PgRepository;
