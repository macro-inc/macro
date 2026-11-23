#![deny(missing_docs)]
//! Part of `agent_session`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound transport adapters for the agent session service.

pub mod axum_router;
pub mod coding_agents;
pub mod routine_sessions;

pub use axum_router::{
    AgentSessionControlState, AgentSessionRouterState, agent_coding_preferences_router,
    agent_sandbox_size_router, agent_session_control_router, agent_session_read_router,
};

#[cfg(feature = "ai_tools")]
pub mod toolset;

/// Internal system event ingress.
pub mod notifications;

/// The schedule ending work registrations that are due.
pub mod work_registration_sweep;
