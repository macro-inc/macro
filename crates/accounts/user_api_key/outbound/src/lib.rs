#![deny(missing_docs)]
//! Part of `user_api_key`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound (driven) adapters for user API keys.

#[cfg(feature = "postgres")]
pub mod pg_user_api_keys_repo;
