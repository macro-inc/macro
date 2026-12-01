#![deny(missing_docs)]
//! Part of `skills`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for skill functionality.

#[cfg(feature = "axum")]
pub mod axum_router;
#[cfg(feature = "ai_tools")]
pub mod toolset;
