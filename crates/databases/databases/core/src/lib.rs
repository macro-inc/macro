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
pub mod entity_property_hydration;
pub mod events;
pub mod journal;
pub mod models;
#[cfg(feature = "view_rows")]
pub mod view_rows;

pub mod storage;

#[cfg(feature = "entity_mutation")]
pub mod entity_mutation;

pub mod ports;

pub mod receipt;

pub mod service;

pub mod sharing;

pub mod transfer;

pub mod duplicate;

/// Retry-safe first database provisioning.
pub mod starter;

/// Atomic provisioning for an entity that owns a database.
pub mod provisioning;
