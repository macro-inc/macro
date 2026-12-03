#![deny(missing_docs)]
//! The `agent_correlation` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
//! - `agent_correlation_core`: the domain: models, ports and services. No I/O.
//! - `agent_correlation_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_correlation_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

pub use agent_attribution::{AgentVerb, context, scope, verb};

/// The domain: models, ports and services. No I/O (`agent_correlation_core`).
pub use agent_correlation_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`agent_correlation_inbound`).
#[cfg(feature = "http")]
pub use agent_correlation_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_correlation_outbound`).
#[cfg(feature = "postgres")]
pub use agent_correlation_outbound as outbound;
