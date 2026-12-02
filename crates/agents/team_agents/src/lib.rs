#![deny(missing_docs)]
//! Facade over the split `team_agents` crates, kept so imports such as
//! `team_agents::domain::...` keep working. New code should depend on the layer it
//! needs:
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
