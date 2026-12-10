#![deny(missing_docs)]
//! Part of `agent_session`: the domain: models, ports and services. No direct concrete I/O.

pub mod action_history;
pub mod activity;
#[cfg(feature = "admission")]
pub mod activity_summary;
pub mod agent_conversation;
/// The agent and model a user's new conversations start on.
pub mod agent_defaults;
/// Current authorization for agent session streams.
pub mod audience;
pub mod auto_archive;
pub mod coding_agents;
pub mod coding_preferences;
pub mod connection;
/// Authorization of user and runtime session controls.
pub mod control;
/// Domain errors and results for agent sessions.
pub mod error;
pub mod events;
pub mod lifecycle;
/// Lifecycle events as their owner's activity.
pub mod lifecycle_activity;
/// The session an agent acted from.
pub mod lineage;
/// Session identities, lifecycle state, and stored records.
pub mod model;
#[cfg(feature = "admission")]
pub mod name_generation;
/// Contracts for storage, runtime access, and other session capabilities.
pub mod ports;
pub mod pull_request;
pub mod pull_request_links;
pub mod read;
pub mod retitle;
mod sandbox_size;
pub mod search;
pub mod service;
pub mod session;
/// The task a session works on, and linking its pull request to it.
pub mod session_task;
/// Session link, channel, and team sharing.
pub mod sharing;
/// Work a session's agent delegates to hidden child sessions.
pub mod subagent_runs;
pub mod updates;

pub mod credentials;

pub mod repository_branch;

/// Owner-authorized session execution for routines.
pub mod routines;

/// Durable activity projection and bounded history backfill.
pub mod turn_state;

/// Repository-matched working branches reported by a session's runtime.
pub mod working_branch;

/// Recovery of sessions abandoned by crashed replicas.
pub mod recovery;

/// Warm session promotion and expiry.
pub mod warm;

/// Visibility policy for standalone session lists.
pub mod list_visibility;

/// User-scoped AI session actions.
pub mod tool_actions;

/// Durable system notifications.
pub mod notifications;

/// Carries session list-field changes to viewers.
pub mod session_list_realtime;

/// Non-blocking per-session ordered delivery for [`ports::AgentSessionRealtime`].
pub mod async_realtime;

/// In-memory port implementations for tests.
#[cfg(any(test, feature = "test-utils"))]
pub mod testing;

use agent_client_protocol::schema::ProtocolVersion;

/// The ACP version spoken by agent sessions.
pub const PROTOCOL_VERSION: ProtocolVersion = ProtocolVersion::V1;

/// Physical directory inside the container where the agent works.
pub const MANAGED_CONTAINER_WORKSPACE: &str = "/workspace";
