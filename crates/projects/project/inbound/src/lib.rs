#![deny(missing_docs)]
//! Part of `project`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound (driving) adapters for initiatives.

pub mod axum_router;

#[cfg(feature = "toolset")]
pub mod toolset;
