#![deny(missing_docs)]
//! Part of `agent_mailbox`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for agent mailboxes.

pub mod axum_router;

#[cfg(feature = "wire")]
pub mod wire;
