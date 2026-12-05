#![deny(missing_docs)]
//! Part of `agent_changes`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound transport adapters for the changes service.

pub mod axum_router;

pub use axum_router::{AgentChangesRouterState, agent_changes_router};
