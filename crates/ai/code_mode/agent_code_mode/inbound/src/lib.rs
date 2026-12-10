#![deny(missing_docs)]
//! Part of `agent_code_mode`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Adapters for tools and session-authorized reads.

pub mod axum_router;
pub mod permission_tools;
pub mod reviews;
pub mod teammate_router;
pub mod toolset;
