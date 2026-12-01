#![deny(missing_docs)]
//! An ACP agent backed by Cursor cloud agents.
//!
//! Cursor's cloud agents are driven over a REST API and observed over SSE;
//! ACP clients (Zed, Macro, any editor) speak newline-delimited JSON-RPC over
//! stdio or an in-process pipe. This crate is the bridge: one ACP session is
//! one Cursor *agent*,
//! one `session/prompt` is one Cursor *run*, and the run's SSE stream is
//! translated into ACP `session/update` notifications as it arrives.
//!
//! The crate is arranged hexagonally:
//!
//! - [`domain`] owns the vocabulary and the logic: the Cursor event types
//!   ([`domain::event`]), the pure translation from those events to ACP
//!   session updates ([`domain::translate`]), the ports the logic needs from
//!   the outside ([`domain::ports`]), and the session service that ties a
//!   prompt to a run ([`domain::service`]).
//! - [`api`] is the Cursor cloud API client: a plain reqwest wrapper over
//!   `api.cursor.com` plus an incremental SSE decoder. It implements the
//!   domain's [`domain::ports::CursorAgents`] and [`domain::ports::RunStream`]
//!   ports and knows nothing about ACP.
//! - [`inbound`] is the ACP adapter: it parses newline-delimited JSON-RPC
//!   frames from any reader, dispatches them to the session service, and
//!   writes responses and notifications to any writer. Nothing else ever
//!   touches that writer. Stdio is one instantiation; an in-process client over a
//!   `tokio::io::duplex` pipe is another.
//! - [`outbound`] holds journal storage, artifact storage, and public prompt-image
//!   fetching. Standalone sessions leave the
//!   repository unset; hosted sessions use the harness repository chooser.
//!
//! The translation is deliberately a state machine
//! ([`domain::translate::TranslateMachine`]) fed one event at a time, mirroring
//! `agent_fold`'s `FoldMachine`: the same vocabulary that renders a live
//! session here can be recorded and re-folded elsewhere, and the two cannot
//! disagree.
//!
//! The domain: vocabulary, translation, ports, and the session service.

/// Walkthrough artifacts and the markdown that presents them.
pub mod artifact;

/// Errors the domain can produce.
pub mod error;

/// The Cursor cloud event vocabulary the translation consumes.
pub mod event;

/// The `<img>` tags Cursor streams for sandbox files, and dropping them.
pub mod inline_image;

/// Identifiers and small value types.
pub mod model;
/// Cursor model catalog expressed as ACP configuration.
pub mod model_options;

/// Slash commands advertised over ACP (`available_commands_update`).
pub mod slash_commands;

/// The capabilities the domain requires from the outside.
pub mod ports;

/// Pasted links resolved into Cursor prompt images.
pub mod prompt_image;

/// The session service: prompts in, translated updates out.
pub mod service;

/// The pure Cursor→ACP translation machine.
pub mod translate;

/// Durable native inputs and their complete replay machine.
pub mod journal;

/// Process-local journal for standalone agents and tests.
pub mod memory_journal;

/// Replaying recorded raw SSE back through decode → translate.
#[cfg(any(test, feature = "test-support"))]
pub mod replay;

/// In-memory port implementations and recorded fixtures, for tests.
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
