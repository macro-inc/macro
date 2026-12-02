//! Facade over the split `scheduled_action` crates, kept so imports such as
//! `scheduled_action::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `scheduled_action_core`: the domain: models, ports and services. No I/O.
//! - `scheduled_action_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `scheduled_action_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`scheduled_action_core`).
pub use scheduled_action_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`scheduled_action_inbound`).
pub use scheduled_action_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`scheduled_action_outbound`).
pub use scheduled_action_outbound as outbound;

pub use scheduled_action_inbound::swagger;
