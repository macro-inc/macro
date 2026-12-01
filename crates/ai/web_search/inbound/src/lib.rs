#![deny(missing_docs)]
//! Part of `web_search`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! HTTP routes and agent tools.

#[cfg(feature = "axum")]
pub mod axum_router;
pub mod toolset;
