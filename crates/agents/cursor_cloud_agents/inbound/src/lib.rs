#![deny(missing_docs)]
//! Part of `cursor_cloud_agents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters — the transports a client drives this agent through.

/// The ACP adapter: newline-delimited JSON-RPC frames over any reader/writer.
pub mod acp;
