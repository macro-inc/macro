#![deny(missing_docs)]
//! GitHub account-linking and installation-sync policy.
//!
//! Owns link, installation, and verified-delivery contracts behind ports.
//!
//! # Architecture
//!
//! - Models, ports, and service orchestration live here.
//! - `github_outbound` owns persistence and provider clients.
//! - `github_inbound` owns HTTP extraction and response mapping.
//!
//! Domain layer: models, ports (trait interfaces), and service implementation.

/// Who receives GitHub App deliveries outside Macro.
pub mod events;

pub mod models;

pub mod ports;

#[cfg(any(feature = "sync", feature = "link"))]
pub mod service;

pub mod broker;
