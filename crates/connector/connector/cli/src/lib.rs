#![deny(missing_docs)]
//! The migration job that re-seals Macro Connect's grants into the connector
//! service's store (`migrate`), over the new store's ports and a reader of
//! Connect's rows (`old::OldStore`). The binary (`connector-migrate`) wires
//! the production adapters; see this crate's `AGENTS.md` for how to run it.

pub mod clients;
pub mod migrate;
pub mod old;
pub mod old_seal;
pub mod pg_source;

pub use migrate::{MigrateError, Options, Outcome, Ports, Report, RowReport, migrate};

#[cfg(test)]
mod fixtures;
