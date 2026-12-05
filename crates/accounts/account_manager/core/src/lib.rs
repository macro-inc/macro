#![deny(missing_docs)]
//! Account managers: an agent account's full access to another account,
//! requested and approved in a DM, following the hexagonal architecture pattern.
//!
//! # Architecture
//!
//! - **domain**: domain models, ports, and the service implementation.
//! - **inbound**: driving adapters (Axum HTTP router).
//! - **outbound**: driven adapters (Postgres repository, DM delivery).
//!
//! Domain layer for account managers.

pub mod models;
pub mod ports;
pub mod service;
