#![deny(missing_docs)]
//! Part of `computer_screen`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Postgres storage and lease-change notifications.

pub mod lease_changes;
pub mod pg;

#[cfg(test)]
mod service_test;
