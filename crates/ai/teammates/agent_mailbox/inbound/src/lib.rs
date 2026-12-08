#![deny(missing_docs)]
//! Part of `agent_mailbox`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for agent mailboxes.

pub mod admin_router;
pub mod axum_router;
pub mod rpc;
pub mod webhook;

pub use agent_mailbox_core::wire;
