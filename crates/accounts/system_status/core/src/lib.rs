#![deny(missing_docs)]
//! Platform status: the banner every Macro user sees while the platform is
//! degraded or down.
//!
//! Macro staff set the status (operational, degraded, or major outage, with a
//! message for the latter two). Every update is kept as history; the newest is
//! the current status, and setting it is broadcast to every open app over the
//! connection gateway.
//!
//! # Architecture
//!
//! - **domain**: models, ports, and the service implementation
//! - **outbound**: PostgreSQL storage and the connection gateway broadcaster
//! - **inbound**: Axum handlers
//!
//! Domain layer: models, ports (trait interfaces), and service implementation.

pub mod models;

#[cfg(feature = "ports")]
pub mod ports;

#[cfg(feature = "ports")]
pub mod service;

/// In-memory port implementations for tests in this family.
#[cfg(all(feature = "ports", any(test, feature = "test-utils")))]
#[doc(hidden)]
pub mod fakes;
