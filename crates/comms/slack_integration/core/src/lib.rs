#![deny(missing_docs)]
//! Browser-staged Slack archive imports, with transport-free lifecycle contracts.
//!
//! Models are always available. Enable `ports` for service and adapter contracts.
//! Enable `postgres` for durable job and upload persistence.
//!
//! Archive import models and inward-facing capability contracts.

pub mod models;
pub mod slack;

#[cfg(feature = "ports")]
pub mod importer;
#[cfg(feature = "ports")]
pub mod maintenance;
#[cfg(feature = "ports")]
pub mod ports;
#[cfg(feature = "ports")]
pub mod reference_reconciliation;
#[cfg(feature = "ports")]
pub mod service;
