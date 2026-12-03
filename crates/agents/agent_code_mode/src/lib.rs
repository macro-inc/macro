#![deny(missing_docs)]
//! The `agent_code_mode` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
//! - `agent_code_mode_core`: the domain: models, ports and services. No I/O.
//! - `agent_code_mode_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_code_mode_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Execution policy and replaceable capabilities.
pub use agent_code_mode_core as domain;

/// Thin MCP tool and authorized HTTP read adapters.
pub use agent_code_mode_inbound as inbound;

/// Toolset dispatch and PostgreSQL persistence.
pub use agent_code_mode_outbound as outbound;
