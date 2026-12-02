#![deny(missing_docs)]
//! Facade over the split `agent_correlation` crates, kept so imports such as
//! `agent_correlation::domain::...` keep working. New code should depend on the layer it
//! needs:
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
