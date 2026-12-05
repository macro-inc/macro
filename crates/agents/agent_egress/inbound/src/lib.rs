#![deny(missing_docs)]
//! Part of `agent_egress`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Adapters the sandbox reaches this crate through.

/// The sandbox-facing HTTP routes.
pub mod axum_router;
