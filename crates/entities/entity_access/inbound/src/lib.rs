#![deny(missing_docs)]
//! Part of `entity_access`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for entity access.
//!
//! These modules contain adapters for incoming requests, such as Axum extractors.

#[cfg(feature = "axum")]
pub mod axum_extractors;
