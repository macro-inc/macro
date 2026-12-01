#![deny(missing_docs)]
//! Facade over the split `agent_egress` crates, kept so imports such as
//! `agent_egress::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_egress_core`: the domain: models, ports and services. No I/O.
//! - `agent_egress_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_egress_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain models, ports, errors, and the service that decides what gets
/// stamped onto which upstream.
pub use agent_egress_core as domain;

/// Adapters the sandbox reaches this crate through.
pub use agent_egress_inbound as inbound;

/// Adapters this crate reaches the rest of the world through.
pub use agent_egress_outbound as outbound;

pub use domain::{approval, error, model, ports, service};
