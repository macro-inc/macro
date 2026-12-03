#![deny(missing_docs)]
//! Favorites: user- and team-scoped ordered collections of entities,
//! following the hexagonal architecture pattern.
//!
//! # Architecture
//!
//! - **domain**: domain models, ports, and the service implementation.
//! - **inbound**: driving adapters (Axum HTTP router and AI toolset).
//! - **outbound**: driven adapters (Postgres repository).
//!
//! Domain layer for favorites.

pub mod models;
pub mod mutation_service;
pub mod ports;
pub mod service;
