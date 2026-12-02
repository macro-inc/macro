#![deny(missing_docs)]
//! Facade over the split `agent_mailbox` crates, kept so imports such as
//! `agent_mailbox::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_mailbox_core`: the domain: models, ports and services. No I/O.
//! - `agent_mailbox_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_mailbox_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`agent_mailbox_core`).
pub use agent_mailbox_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`agent_mailbox_inbound`).
#[cfg(feature = "inbound")]
pub use agent_mailbox_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_mailbox_outbound`).
#[cfg(feature = "outbound")]
pub use agent_mailbox_outbound as outbound;

/// Request and response bodies of the agent mailbox routes.
#[cfg(feature = "inbound")]
pub use agent_mailbox_inbound::wire;
