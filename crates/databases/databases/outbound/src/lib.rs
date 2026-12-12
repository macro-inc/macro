#![deny(missing_docs)]
//! Part of `databases`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Driven adapters: Postgres persistence, cells through the properties
//! adapter, entity access for grants, and the table-event publisher.

pub mod entity_access_creators;
pub mod entity_access_directory;

#[cfg(feature = "postgres")]
pub mod pg_databases_repo;

#[cfg(feature = "postgres")]
pub mod pg_entity_property_hydrator;

#[cfg(all(feature = "postgres", feature = "view_rows"))]
pub mod pg_view_rows;

#[cfg(feature = "postgres")]
mod viewer_access;

#[cfg(feature = "postgres")]
pub mod pg_definition_store;

/// Atomic starter database persistence.
#[cfg(feature = "postgres")]
pub mod pg_starter;

#[cfg(feature = "postgres")]
pub mod pg_cell_store;

#[cfg(feature = "gateway")]
pub mod gateway_event_publisher;

#[cfg(feature = "postgres")]
pub mod wiring;

/// The one-off backfill of formula columns' stored cells.
#[cfg(feature = "postgres")]
pub mod backfill;
