#![deny(missing_docs)]
//! The `agent_preview` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `agent_preview_core`: the domain: models, ports and services. No I/O.
//! - `agent_preview_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_preview_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Preview policies and capabilities, independent of HTTP and SSH.
pub use agent_preview_core as domain;

/// HTTP, MCP and SSH entry points.
pub use agent_preview_inbound as inbound;

/// Transport implementations for domain capabilities.
pub use agent_preview_outbound as outbound;
