#![deny(missing_docs)]
//! Authorization domain models, ports, and credential policy services.
//!
//! Credential verification adapters and Axum extractors live in sibling crates;
//! see the `macro_authorization` facade for the extractor and policy table.

/// Bot credential authorization policy.
pub mod bot_authorizer;
/// Harness credential authorization policy.
pub mod harness_authorizer;
/// Models produced and consumed by the authorization domain.
pub mod models;
/// Interfaces that connect the authorization domain to its adapters.
pub mod ports;
/// Authorization service implementation.
pub mod service;
/// User API key credential authorization policy.
pub mod user_api_key_authorizer;
