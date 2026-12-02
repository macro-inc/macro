//! Facade over the split `agent_trigger` crates, kept so imports such as
//! `agent_trigger::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_trigger_core`: the domain: models, ports and services. No I/O.
//! - `agent_trigger_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`agent_trigger_core`).
pub use agent_trigger_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_trigger_outbound`).
#[cfg(feature = "outbound")]
pub use agent_trigger_outbound as outbound;
