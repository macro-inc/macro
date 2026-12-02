#![deny(missing_docs)]
//! Facade over the split `codex_connection` crates, kept so imports such as
//! `codex_connection::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `codex_connection_core`: the domain: models, ports and services. No I/O.
//! - `codex_connection_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Connection policy and independently replaceable ports.
pub use codex_connection_core as domain;

/// PostgreSQL storage and KMS envelope encryption.
pub use codex_connection_outbound as outbound;
