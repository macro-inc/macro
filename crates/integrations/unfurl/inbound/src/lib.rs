#![deny(missing_docs)]
//! Part of `unfurl`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters that drive the unfurl domain.

#[cfg(feature = "axum")]
pub mod axum_router;
