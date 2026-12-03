#![deny(missing_docs)]
//! The `agent_git` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `agent_git_core`: the domain: models, ports and services. No I/O.
//! - `agent_git_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_git_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

pub use agent_git_core::api;

#[cfg(feature = "client")]
pub use agent_git_outbound::client;

/// The domain: models, ports and services. No I/O (`agent_git_core`).
pub use agent_git_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`agent_git_inbound`).
#[cfg(feature = "inbound")]
pub use agent_git_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_git_outbound`).
#[cfg(feature = "outbound")]
pub use agent_git_outbound as outbound;
