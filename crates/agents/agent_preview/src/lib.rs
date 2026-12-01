#![deny(missing_docs)]
//! Facade over the split `agent_preview` crates, kept so imports such as
//! `agent_preview::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_preview_core`: the domain: models, ports and services. No I/O.
//! - `agent_preview_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_preview_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Preview policies and capabilities, independent of HTTP and SSH.
pub use agent_preview_core as domain;

/// HTTP, MCP and SSH entry points.
pub use agent_preview_inbound as inbound;

/// Transport implementations for domain capabilities.
pub use agent_preview_outbound as outbound;
