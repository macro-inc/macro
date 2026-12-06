#![deny(missing_docs)]
//! Agent teammates' wakes, the runs of their brain that a spending limit lets
//! finish.
//!
//! - The Anthropic gateway stamps each of a teammate's model calls on its
//!   wake, by the server's clock; the runtime marks the wake finished.
//! - What a teammate costs is not measured here: its model calls are priced
//!   at API prices in `ai_usage` and charged by `ai_billing`, like any
//!   seat's.
//!
//! # Architecture
//!
//! - **domain**: wakes, ports and the service.
//! - **outbound**: the Postgres wake ledger (feature `outbound`).
//!
//! The HTTP routes and the gateway hook live in `agent_harness_service`,
//! which authenticates teammates by their own API key.
//!
//! Domain layer: models, ports and the service.

pub mod credits;
pub mod models;
pub mod ports;
pub mod service;
