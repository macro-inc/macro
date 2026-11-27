#![deny(missing_docs)]
//! Facade over the split `agent_session_realtime` crates, kept so imports such as
//! `agent_session_realtime::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_session_realtime_core`: the domain: models, ports and services. No I/O.
//! - `agent_session_realtime_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Ports and the fan-out service.
pub use agent_session_realtime_core as domain;

/// The Redis Stream publisher and consumer.
#[cfg(feature = "redis")]
pub use agent_session_realtime_outbound as outbound;
