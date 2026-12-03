#![deny(missing_docs)]
//! The `codex_connection` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `codex_connection_core`: the domain: models, ports and services. No I/O.
//! - `codex_connection_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Connection policy and independently replaceable ports.
pub use codex_connection_core as domain;

/// PostgreSQL storage and KMS envelope encryption.
pub use codex_connection_outbound as outbound;
