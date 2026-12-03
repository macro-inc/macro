//! The `agent_trigger` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `agent_trigger_core`: the domain: models, ports and services. No I/O.
//! - `agent_trigger_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`agent_trigger_core`).
pub use agent_trigger_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_trigger_outbound`).
#[cfg(feature = "outbound")]
pub use agent_trigger_outbound as outbound;
