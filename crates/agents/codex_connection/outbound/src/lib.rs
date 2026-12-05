#![deny(missing_docs)]
//! Part of `codex_connection`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Provider-independent encrypted persistence implementations.

/// AWS KMS envelope encryption for arbitrarily sized OAuth payloads.
pub mod cipher;
/// PostgreSQL owner transaction locking and encrypted state persistence.
pub mod postgres;
