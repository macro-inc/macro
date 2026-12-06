#![deny(missing_docs)]
//! Part of `databases`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Driving adapters: the Axum database and starter provisioning routers, and
//! the AI toolset.

pub mod axum_router;

/// Authenticated starter provisioning endpoint.
pub mod starter_router;

#[cfg(feature = "ai_tools")]
pub mod toolset;
