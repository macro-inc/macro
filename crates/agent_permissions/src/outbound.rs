//! Adapters: the in-memory catalog and the Postgres store.

pub mod memory_catalog;
#[cfg(feature = "postgres")]
pub mod pg;
