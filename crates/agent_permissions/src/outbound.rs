//! Adapters: the in-memory catalog, the SDK kind table's catalog, and the
//! Postgres store.

pub mod memory_catalog;
#[cfg(feature = "postgres")]
pub mod pg;
#[cfg(feature = "postgres")]
pub mod pg_document_kinds;
#[cfg(feature = "sdk-catalog")]
pub mod sdk_catalog;
