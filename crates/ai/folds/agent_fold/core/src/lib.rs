#![deny(missing_docs)]
//! Folds an agent session's protocol log into renderable messages, and
//! serves them as if they were stored.
//!
//! An agent session is recorded as a flat log of Agent Runtime Protocol
//! frames - `agent_session_log`, modelled by
//! [`crate::log::AgentSessionLog`]. That log is faithful but unreadable: a
//! single session is hundreds of streamed chunks, tool-call patches and
//! token-usage reports. This crate collapses it into the handful of messages
//! a person would recognize as the story of the session.
//!
//! This crate is the bottom of the agent session stack: it owns the log
//! vocabulary ([`crate::log`]) and the fold over it, and `agent_session` -
//! which stores the log and orchestrates comms - depends on this crate, not
//! the other way around.
//!
//! Nothing here is persisted. The fiction of the crate is that folded
//! messages live in a database: [`crate::ports::FoldedMessageRepo`] is a
//! repository-shaped query API, and
//! [`crate::service::FoldedMessageService`] answers it by delegating to
//! [`crate::ports::FoldSession`], which folds through
//! [`crate::ports::LogRepo`] - the one capability it asks of whoever stores
//! the log. Because the messages are re-derived each time, the vocabulary in
//! [`crate::model`] can change without a migration.
//!
//! A caller that follows a session rather than querying it uses the fold
//! directly, as a machine: [`crate::fold::FoldMachineImpl`] takes log frames
//! one at a time through [`crate::ports::FoldMachine`] and reports which
//! message each one changed. That is the same fold - the batch form is a loop
//! over the machine - so a session rendered from the stream and the same
//! session rendered from a reload cannot disagree.
//!
//! The domain speaks only its own vocabulary - turns, tool calls,
//! permissions - and names no display type. Rendering it as something a
//! surface can show (a comms channel message or otherwise) is left to
//! whoever calls this crate.
//!
//! Querying a session, as the rest of the system does:
//!
//! ```no_run
//! use agent_fold_core::log::AgentSessionId;
//! use agent_fold_core::ports::{FoldedMessageRepo, LogRepo};
//! use agent_fold_core::service::FoldedMessageService;
//!
//! # async fn run<R>(repo: R, session: AgentSessionId) -> Result<(), rootcause::Report>
//! # where R: LogRepo + Sync {
//! let messages = FoldedMessageService::new(repo);
//! for message in messages.messages(session).await? {
//!     println!("{:?} said {} part(s)", message.author, message.parts.len());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Domain layer: the message vocabulary, the fold that derives it, and the
//! ports through which it is queried and fed.

/// Frames the fold could not account for.
mod error;
/// Collapsing a protocol log into messages.
pub mod fold;
/// Harness-specific `_meta` and raw-input extraction.
pub mod harness;
/// Durable snapshot and live-row ingestion around the append-only protocol fold.
pub mod ingestion;
/// A fold that also reports what each frame meant for the turn.
pub mod lifecycle;
/// The raw log vocabulary the fold consumes.
pub mod log;
/// The renderable message vocabulary.
pub mod model;
/// Projection of ACP model configuration into domain model choices.
pub mod model_selection;
/// The driving query port and the driven log-source port.
pub mod ports;
/// The domain service answering queries by folding on read.
pub mod service;
/// Agent-advertised session settings projected out of ACP.
pub mod session_config;
/// Unconfirmed client actions folded on a fork of the confirmed history.
pub mod speculation;

#[cfg(test)]
mod test;

/// Native transcript normalization contract.
pub mod transcript;

/// In-memory port implementations and recorded fixtures, for tests.
#[cfg(any(test, feature = "test-utils"))]
pub mod testing;
