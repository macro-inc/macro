#![deny(missing_docs)]
//! Foreign entity hexagonal architecture crate.
//!
//! Encapsulates CRUD operations for external entity mappings using a
//! ports-and-adapters pattern.
//!
//! # Architecture
//!
//! - Models, ports, and service implementation live here.
//! - `foreign_entity_outbound` owns external persistence adapters.
//!
//! Domain layer: models, ports, and service implementation.

pub mod models;

#[cfg(feature = "ports")]
pub mod ports;

#[cfg(feature = "service")]
pub mod service;
