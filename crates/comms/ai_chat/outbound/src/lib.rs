#![deny(missing_docs)]
//! Part of `ai_chat`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for the chat domain.

/// Postgres-backed implementation of [`ai_chat_core::ports::ChatRepo`].
pub mod postgres;
