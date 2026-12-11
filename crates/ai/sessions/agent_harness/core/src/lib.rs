#![deny(missing_docs)]
//! Container transports for sandboxed coding-agent sessions.
//!
//! Agent harness orchestration and container providers.

/// Continuing a session once its owner connects the app it waited on.
pub mod app_connections;
/// Fresh ACP capability discovery without creating an agent session.
pub mod capability_discovery;
pub mod conversation_turns;
/// Agent conversations in channels: who may prompt them, and their sessions.
pub mod conversations;
pub mod error;
pub mod external_replies;
/// How many sessions in one agent teammate's chain may run a turn at once.
pub mod fanout;
pub mod model;
/// Which lifecycle facts become notifications for people, and for whom.
pub mod notifications;
/// Whose authority a system wake caused by the owner's own click runs with.
pub mod owner_wakes;
/// A shared record of sessions with a command admitted but not yet resolved,
/// consulted by container managers' idle reapers.
pub mod pending;
pub mod ports;
/// Which channel messages an agent's reply is shown through.
pub mod presenter;
/// The per-session queue of turn-occupying actions awaiting their turn.
pub mod queue;
/// Archiving a session once its runtime session is deliberately closed.
pub mod runtime_closed;
/// The live runtime connections this replica holds.
pub mod runtime_registry;
/// Compute resources for a sandbox size.
pub mod sandbox;
/// The harness orchestrator: containers, announcements, and trigger commands.
pub mod service;
/// Structured OpenTelemetry dimensions and metrics for harness operations.
pub mod telemetry;
/// Policy for turning broker trigger events into harness work.
pub mod trigger_router;

/// Per-owner hosted Codex runtime authorization.
pub mod codex;

/// Auto mode: whether a composer prompt goes to a chat or a coding agent.
pub mod mode_choice;
/// Compatible agent model discovery.
pub mod model_load;
/// Admitted model-backed repository choice, with deterministic paths kept free.
pub mod repository_choice;
/// Repository selection and fallback policy for hosted coding sessions.
pub(crate) mod repository_selection;

/// Test doubles for the ports.
pub mod testing;
