#![deny(missing_docs)]
//! Facade over the split `agent_changes` crates, kept so imports such as
//! `agent_changes::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_changes_core`: the domain: models, ports and services. No I/O.
//! - `agent_changes_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_changes_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain models, the patch reader, ports, and the changes service.
pub use agent_changes_core as domain;

/// Inbound HTTP adapter.
#[cfg(feature = "inbound")]
pub use agent_changes_inbound as inbound;

/// Adapters implementing the domain ports for external systems.
#[cfg(feature = "outbound")]
pub use agent_changes_outbound as outbound;

/// In-memory port implementations for tests.
#[cfg(any(test, feature = "test-utils"))]
pub use agent_changes_core::testing;
