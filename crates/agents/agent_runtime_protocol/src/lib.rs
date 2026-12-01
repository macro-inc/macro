#![deny(missing_docs)]
//! Facade over the split `agent_runtime_protocol` crates, kept so imports such as
//! `agent_runtime_protocol::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_runtime_protocol_core`: the domain: models, ports and services. No I/O.
//! - `agent_runtime_protocol_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Protocol schema, role-oriented connections, and the runtime wire port.
pub use agent_runtime_protocol_core as domain;

/// Adapters implementing the domain wire port over physical transports.
#[cfg(feature = "transport")]
pub use agent_runtime_protocol_outbound as outbound;

/// Utilities for asserting direction-labelled JSON messages at the wire boundary.
#[cfg(all(any(test, feature = "test-utils"), any(feature = "transport")))]
pub use agent_runtime_protocol_outbound::testing;
