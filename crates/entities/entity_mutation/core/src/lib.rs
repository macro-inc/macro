#![deny(missing_docs)]
//! Unified entity mutation domain contract.
//!
//! This crate defines the canonical mutation vocabulary used by API adapters.
//! Concrete services preserve each entity domain's authorization and business
//! rules while presenting one capability-oriented surface to callers.

/// Per-capability mutation traits implemented by each entity domain.
pub mod capability;

mod models;

mod ports;
