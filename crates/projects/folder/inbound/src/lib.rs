#![deny(missing_docs)]
//! Part of `folder`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the projects domain.
//!
//! Axum routing is introduced as project routes migrate into this crate.

/// Axum project route adapter.
#[cfg(feature = "axum")]
pub mod axum_router;

/// AI toolset adapter.
#[cfg(feature = "ai_tools")]
pub mod toolset;
