#![deny(missing_docs)]
//! Part of `agent_preview`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Implementations of preview transport capabilities.

/// Open forwarded channels on a registered SSH connection.
pub mod ssh_tunnel;

/// Postgres preview ownership and credentials.
pub mod postgres;

/// Direct replica transport.
pub mod peer;
