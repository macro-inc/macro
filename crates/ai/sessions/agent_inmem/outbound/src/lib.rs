// The skill service's listing future, laid out inside a turn, needs more than
// the default query depth with production adapters.
#![recursion_limit = "256"]
#![deny(missing_docs)]
//! Part of `agent_inmem`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for session logging and agent management.

pub mod acp_mcp;
/// Holding Macro's own tools for the owner, through the egress approvals.
pub mod approval_gate;
pub mod egress_mcp;
pub mod gemini_replay;
pub mod local_attachments;
pub mod log_frames;
pub mod manager;
pub mod tool_catalog;
