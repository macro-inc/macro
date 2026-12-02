#![deny(missing_docs)]
//! Part of `slack_integration`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Transport adapters for administrator import use cases.

#[cfg(feature = "inbound")]
pub mod axum_router;
#[cfg(feature = "worker")]
pub mod worker;
