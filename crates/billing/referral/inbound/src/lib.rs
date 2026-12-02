#![deny(missing_docs)]
//! Part of `referral`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound handlers for referral crate

#[cfg(feature = "axum")]
pub mod axum_router;
