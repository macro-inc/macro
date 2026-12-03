#![deny(missing_docs)]
//! The `agent_runtime_protocol` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `agent_runtime_protocol_core`: the domain: models, ports and services. No I/O.
//! - `agent_runtime_protocol_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Protocol schema, role-oriented connections, and the runtime wire port.
pub use agent_runtime_protocol_core as domain;

/// Adapters implementing the domain wire port over physical transports.
#[cfg(feature = "transport")]
pub use agent_runtime_protocol_outbound as outbound;

/// Utilities for asserting direction-labelled JSON messages at the wire boundary.
#[cfg(all(feature = "test-utils", feature = "transport"))]
pub use agent_runtime_protocol_outbound::testing;
