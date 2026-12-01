// The skill service's listing future, laid out inside a turn, needs more than
// the default query depth with production adapters.
#![recursion_limit = "256"]
#![deny(missing_docs)]
//! Facade over the split `agent_inmem` crates, kept so imports such as
//! `agent_inmem::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_inmem_core`: the domain: models, ports and services. No I/O.
//! - `agent_inmem_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_inmem_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`agent_inmem_core`).
pub use agent_inmem_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`agent_inmem_inbound`).
pub use agent_inmem_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_inmem_outbound`).
pub use agent_inmem_outbound as outbound;

pub use agent_inmem_inbound::rig_engine;

#[cfg(test)]
pub(crate) use agent_inmem_core::testing;
