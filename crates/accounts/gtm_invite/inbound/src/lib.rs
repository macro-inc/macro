#![deny(missing_docs)]
//! Part of `gtm_invite`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the GTM invite crate.

#[cfg(feature = "axum")]
pub mod axum_router;
