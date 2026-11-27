#![deny(missing_docs)]
//! Macro Databases: tables of typed rows whose cells are entity properties,
//! with domain policy and orchestration over ports. Separate inbound and
//! outbound crates own Axum, agent-tool, and Postgres adapters.
//!
//! Domain layer: models, ports, the viewer's catalog, and the service
//! implementation.

pub mod activity;
pub mod catalog;
pub mod derivation;
pub mod events;
pub mod journal;
pub mod models;
#[cfg(feature = "view_rows")]
pub mod view_rows;

#[cfg(feature = "ports")]
pub mod storage;

#[cfg(feature = "entity_mutation")]
pub mod entity_mutation;

#[cfg(feature = "ports")]
pub mod ports;

#[cfg(feature = "ports")]
pub mod receipt;

#[cfg(feature = "ports")]
pub mod service;

#[cfg(feature = "ports")]
pub mod sharing;

#[cfg(feature = "ports")]
pub mod transfer;

#[cfg(feature = "ports")]
pub mod duplicate;

/// Retry-safe first database provisioning.
#[cfg(feature = "ports")]
pub mod starter;

/// Atomic provisioning for an entity that owns a database.
#[cfg(feature = "ports")]
pub mod provisioning;

// This existing regression must share the core's private restoration entry point.
// Compile the canonical providers only for the original postgres + gateway test gate.
#[cfg(all(test, feature = "postgres", feature = "gateway"))]
extern crate self as databases_core;
#[cfg(all(test, feature = "postgres", feature = "gateway"))]
mod inverse_replay_test;
#[cfg(all(test, feature = "postgres", feature = "gateway"))]
use inverse_replay_test::{
    entity_access_directory, gateway_event_publisher, pg_cell_store, pg_databases_repo,
    pg_definition_store, wiring,
};
