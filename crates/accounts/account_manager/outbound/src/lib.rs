#![deny(missing_docs)]
//! Part of `account_manager`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound (driven) adapters for account managers.

pub mod dm_delivery;
#[cfg(feature = "postgres")]
pub mod pg_account_manager_repo;
