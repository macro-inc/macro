#![deny(missing_docs)]
//! Part of `teams`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the teams domain.

pub mod axum_router;

pub mod invite_reminder_worker;

#[cfg(feature = "ai_tools")]
pub mod toolset;
