#![deny(missing_docs)]
//! The interface language each user picks for themselves.
//!
//! # Architecture
//!
//! - **domain**: the error type, the repository port, and the service
//! - **outbound**: the PostgreSQL repository (`postgres` feature)
//! - **inbound**: the Axum router (`inbound` feature)
//!
//! Domain layer: models, ports, and the service implementation.

pub mod models;

#[cfg(feature = "ports")]
pub mod ports;

#[cfg(feature = "ports")]
pub mod service;
