#![deny(missing_docs)]
//! Part of `user_language`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for the user language crate.

#[cfg(feature = "postgres")]
pub mod pg_user_language_repo;
