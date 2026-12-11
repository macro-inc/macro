#![deny(missing_docs)]
//! Part of `favorites`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound (driven) adapters for favorites.

#[cfg(feature = "postgres")]
pub mod merge;
#[cfg(feature = "postgres")]
pub mod pg_favorites_repo;
#[cfg(feature = "postgres")]
pub mod removal;
