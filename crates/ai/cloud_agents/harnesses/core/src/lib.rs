#![deny(missing_docs)]
//! User-run agent harness (macrod) registration hex crate.
//!
//! A harness is a daemon a user runs on their own machine to serve agent
//! sessions with a local AI harness. This crate owns the harness registry:
//! device-code pairing (create, approve, claim), the harness list the settings
//! UI renders, revocation, and the bound-agent listing the daemon reconciles
//! its webhook feed from.
//!
//! Harness domain.

/// Provider accounts signed in on machines.
pub mod account_logins;
/// Domain models.
pub mod models;
/// Ports connecting the domain to its adapters.
pub mod ports;
/// Domain service implementation.
pub mod service;
/// Pairing code, device secret, and harness token generation.
pub mod tokens;
