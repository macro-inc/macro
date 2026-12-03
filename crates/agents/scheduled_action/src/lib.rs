//! The `scheduled_action` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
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
