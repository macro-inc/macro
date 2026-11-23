#![deny(missing_docs)]
//! GitHub pull requests stored as foreign entity records.
//!
//! Owns the pull request model, the rules for merging refreshed pull request data into what is
//! already stored, the typed `github_pull_request` columns read from that data, and the service
//! that writes pull request records and lists the ones a caller can see.
//!
//! # Architecture
//!
//! - **domain**: Contains domain models, ports, and service implementation.
//! - **inbound**: Contains the HTTP API adapters.
//! - **outbound**: Contains adapters for external persistence systems.
//!
//! Domain layer: models, ports, and service implementation.

/// Broker envelopes and the generic publisher over the core broker port.
pub mod broker;

pub mod models;

/// Committed pull request facts.
pub mod events;

#[cfg(feature = "ports")]
pub mod ports;

#[cfg(feature = "service")]
pub mod service;
