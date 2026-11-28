#![deny(missing_docs)]
//! Part of `teams`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the teams domain.

#[cfg(feature = "axum")]
pub mod axum_router;

#[cfg(feature = "ports")]
pub mod invite_reminder_worker;

#[cfg(feature = "ai_tools")]
pub mod toolset;

#[cfg(any(feature = "axum", feature = "ports", feature = "ai_tools"))]
pub(crate) use teams_core as sdk_domain;
