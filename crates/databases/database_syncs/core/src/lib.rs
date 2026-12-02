#![deny(missing_docs)]
//! Synced tables: a table of a Macro database kept in sync with an outside
//! source (Granola meetings, a Notion data source) by a background worker.
//! Each run upserts the source's rows by their external id, through the
//! databases service, acting as the sync's creator.
//!
//! Domain layer: models, the column and row plans, ports and the service.

pub mod columns;
pub mod models;
pub mod plan;
pub mod ports;
pub mod service;
pub mod source;

pub(crate) mod trace_context;
