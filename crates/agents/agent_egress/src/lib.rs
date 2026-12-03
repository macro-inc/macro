#![deny(missing_docs)]
//! The `agent_egress` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
