// The skill service's listing future, laid out inside a turn, needs more than
// the default query depth with production adapters.
#![recursion_limit = "256"]
#![deny(missing_docs)]
//! The in-memory agent runtime: an ACP agent served in-process.
//!
//! The sandboxed harness provisions a container per session and speaks ACP to
//! it over a WebSocket; this crate is the other runtime flavor. It serves the
//! agent side of ACP on an in-process channel, so a session starts in
//! milliseconds and its transport never leaves the process. The agentic loop
//! is the same one the rest of the product uses ([`agent_loop::AgentLoop`] over the
//! Macro toolset), adapted to ACP: prompts run turns, stream parts become
//! `session/update` notifications, and the existing session log, fold, and UI
//! consume them unchanged.
//!
//! The seams:
//!
//! - [`domain::engine::TurnEngine`] runs one conversational turn and streams
//!   [`agent_loop::StreamPart`]s back; [`rig_engine::RigTurnEngine`] is the
//!   production composition root.
//! - [`outbound::manager::InMemAgentManager`] provisions per-session agent
//!   tasks and hands the harness the [`agent_runtime_protocol`] transport it
//!   expects from any container manager.
//!
//! The in-memory agent's domain: the turn engine seam, per-session state, and
//! the ACP agent surface.

pub mod admission;
pub mod agent;
/// Which model an Auto turn runs on.
pub mod auto_model;
pub mod engine;
/// Per-session experimental agent capabilities resolved once at session open.
pub mod experiments;
pub mod gemini_replay;
pub mod mcp;
pub mod model_access;
/// ACP session configuration generated from the turn engine catalog.
pub mod model_options;
/// Models this runtime advertises, including routed Fireworks and Gemini ids.
pub mod models;
pub mod replay;
pub mod session;
pub mod session_prompt;
/// Which of the user's skills a turn loads on its own, and where they sit.
pub mod skill_routing;
/// Whether one of Macro's own tools may run in this turn.
pub mod tool_gate;
pub mod tool_mode;
pub mod tool_stream;
/// Where a turn's SDK documentation sits: on the request that asked for it.
pub mod turn_docs;
pub mod user_input;

#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
#[allow(missing_docs)]
pub mod testing;
