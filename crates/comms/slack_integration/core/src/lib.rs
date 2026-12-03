#![deny(missing_docs)]
//! Browser-staged Slack archive imports, with transport-free lifecycle contracts.
//!
//! Models are always available. Enable `ports` for service and adapter contracts.
//! Enable `postgres` for durable job and upload persistence.
//!
//! Archive import models and inward-facing capability contracts.

pub mod models;
pub mod slack;

pub mod importer;
pub mod maintenance;
pub mod ports;
pub mod reference_reconciliation;
pub mod service;
