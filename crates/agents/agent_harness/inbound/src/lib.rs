#![deny(missing_docs)]
//! Part of `agent_harness`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters: how a run gets triggered.
//!
//! Thin by construction - decode the broker message, ask the domain whether it
//! is addressed to us, hand one value inward. No policy lives here.

/// Continuing a session after its owner connects an app.
pub mod app_connections;
/// Authenticated ACP capability discovery.
pub mod capability_discovery;
/// Authenticated agent conversation metadata and controls.
pub mod conversations;
pub mod kafka;
/// Authenticated Auto mode choice for the agent composer.
pub mod mode_choice;
/// Authenticated model discovery.
pub mod model_load;
/// Authenticated repository and branch listing.
pub mod repositories;
pub mod runtime_gateway;
/// Answering tool calls held for the session owner's approval.
pub mod tool_approvals;
