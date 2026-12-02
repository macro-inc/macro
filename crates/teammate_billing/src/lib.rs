#![deny(missing_docs)]
//! Agent teammates' wakes, the runs of their brain, and their monthly
//! spending limits, which let a wake that was running finish.
//!
//! - The brain gateways stamp each of a teammate's model calls on its wake,
//!   by the server's clock; the runtime marks the wake finished.
//! - One cap (`domain::cap`) on every brain route holds the limits.
//! - What a teammate costs is not measured here: its model calls are priced
//!   at API prices in `ai_usage` and charged by `ai_billing`, like any
//!   seat's.
//!
//! # Architecture
//!
//! - **domain**: wakes, limits, the cap, ports and the services.
//! - **outbound**: the Postgres wake ledger and limits (feature `outbound`).
//!
//! The HTTP routes and the gateway hook live in `agent_harness_service`,
//! which authenticates teammates by their own API key.

pub mod domain;

#[cfg(feature = "outbound")]
pub mod outbound;
