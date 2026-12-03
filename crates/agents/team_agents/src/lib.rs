#![deny(missing_docs)]
//! The `team_agents` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `team_agents_core`: the domain: models, ports and services. No I/O.
//! - `team_agents_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `team_agents_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`team_agents_core`).
pub use team_agents_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`team_agents_inbound`).
#[cfg(feature = "inbound")]
pub use team_agents_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`team_agents_outbound`).
#[cfg(feature = "outbound")]
pub use team_agents_outbound as outbound;
