#![deny(missing_docs)]
//! Part of `agent_harness`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters: the concrete providers, stores, and carriers the domain
//! ports are satisfied by.

pub mod agent_prompt_composer;
pub mod calendar_time_zones;
pub mod channel_announcer;
pub mod channel_prompt_context;
pub mod connected_apps;
pub mod containers;
/// Durable agent conversation turn journal.
pub mod conversation_turns;
pub mod cursor;
pub mod daytona;
pub mod egress;
pub mod external_replies;
pub mod fanout_slots;
pub mod forward;
pub mod github_branches;
pub mod github_repositories;
pub mod local;
pub(crate) mod managed_containers;
pub mod notifications;
pub(crate) mod provision;
pub mod routing;
pub use agent_harness_core::runtime_registry;
pub mod session_projects;
pub mod session_tasks;
pub mod sidecar;
pub mod tool_approvals;

/// Provider-neutral in-process ACP transport.
pub mod acp_pipe;
/// Per-owner Codex cloud runtime.
pub mod codex;

/// Install the process-wide TLS provider used by outbound clients.
pub fn install_tls_provider() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

#[cfg(test)]
mod testing;
