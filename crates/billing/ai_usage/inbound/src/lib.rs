#![deny(missing_docs)]
//! Part of `ai_usage`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters.

pub mod axum_router;
pub mod models;

pub use axum_router::{AiUsageRouterState, ai_usage_router};
