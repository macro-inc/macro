#![deny(missing_docs)]
//! Part of `external_chat`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Postgres repositories.
pub mod pg;

/// `NOTIFY` channels and payloads DSS listens on.
pub mod signals;
