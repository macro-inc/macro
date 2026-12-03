// The skill service's listing future, laid out inside a turn, needs more than
// the default query depth with production adapters.
#![recursion_limit = "256"]
#![deny(missing_docs)]
//! The `agent_inmem` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
