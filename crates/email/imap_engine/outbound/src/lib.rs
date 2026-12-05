#![deny(missing_docs)]
//! Part of `imap_engine`: Postgres persistence, KMS credential encryption and
//! the pinned TLS mail transport.
pub mod crypto;
pub mod discovery;
pub mod network;
pub mod postgres;
pub mod protocol;
pub mod provider_hint;
