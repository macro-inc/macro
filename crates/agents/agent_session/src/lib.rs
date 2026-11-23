//! Facade over the split `agent_session` crates, kept so imports such as
//! `agent_session::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_session_core`: the domain: models, ports and services. No direct concrete I/O.
//! - `agent_session_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_session_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No direct concrete I/O (`agent_session_core`).
pub use agent_session_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`agent_session_inbound`).
#[cfg(feature = "inbound")]
pub use agent_session_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_session_outbound`).
#[cfg(feature = "outbound")]
pub use agent_session_outbound as outbound;

pub use agent_session_core::{MANAGED_CONTAINER_WORKSPACE, PROTOCOL_VERSION};

/// In-memory port implementations for tests.
#[cfg(any(test, feature = "test-utils"))]
pub use agent_session_core::testing;
