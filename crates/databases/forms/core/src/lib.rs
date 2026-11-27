#![deny(missing_docs)]
//! Macro Forms: questionnaires that are views of a database table, behind a
//! domain service with Axum and Postgres adapters. Answers land as rows of
//! the table through the databases service; the form keeps presentation and
//! a ledger of who responded.
//!
//! Domain layer: models, ports, events, activity and the service.

pub mod activity;
pub mod events;
pub mod models;

#[cfg(feature = "ports")]
pub mod collaboration;

#[cfg(feature = "ports")]
pub mod drafts;

#[cfg(feature = "entity_mutation")]
pub mod entity_mutation;

#[cfg(feature = "ports")]
pub mod ports;

#[cfg(feature = "ports")]
pub mod service;

#[cfg(feature = "ports")]
pub mod sharing;

#[cfg(feature = "ports")]
pub mod authoring;

// Compile the canonical adapter against this core only for its existing
// repository-backed namespace regression; normal core builds own no adapter.
#[cfg(all(test, feature = "outbound"))]
extern crate self as forms_core;

#[cfg(all(test, feature = "outbound"))]
#[path = "../../outbound/src/form_ids.rs"]
mod form_ids;
