#![deny(missing_docs)]
//! Facade over the split `agent_git` crates, kept so imports such as
//! `agent_git::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_git_core`: the domain: models, ports and services. No I/O.
//! - `agent_git_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_git_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

pub use agent_git_core::api;

#[cfg(all(feature = "client", any(feature = "outbound")))]
pub use agent_git_outbound::client;

/// The domain: models, ports and services. No I/O (`agent_git_core`).
pub use agent_git_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`agent_git_inbound`).
#[cfg(feature = "inbound")]
pub use agent_git_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_git_outbound`).
#[cfg(feature = "outbound")]
pub use agent_git_outbound as outbound;
