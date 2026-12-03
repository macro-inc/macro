#![deny(missing_docs)]
//! The `agent_session_realtime` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `agent_session_realtime_core`: the domain: models, ports and services. No I/O.
//! - `agent_session_realtime_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Ports and the fan-out service.
pub use agent_session_realtime_core as domain;

/// The Redis Stream publisher and consumer.
#[cfg(feature = "redis")]
pub use agent_session_realtime_outbound as outbound;
