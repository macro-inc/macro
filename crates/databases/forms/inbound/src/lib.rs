#![deny(missing_docs)]
//! Part of `forms`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Driving adapters for HTTP and AI workflows.

#[cfg(feature = "inbound")]
pub mod axum_router;

#[cfg(feature = "ai_tools")]
pub mod toolset;
