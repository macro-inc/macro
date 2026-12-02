#![deny(missing_docs)]
//! Facade over the split `stripe_inbox` crates, kept so imports such as
//! `stripe_inbox::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `stripe_inbox_core`: the domain: models, ports and services. No I/O.
//! - `stripe_inbox_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `stripe_inbox_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`stripe_inbox_core`).
pub use stripe_inbox_core as domain;

/// The SDK binding the facade pins the core to.
pub use stripe_sdk_types::StripeSdk;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`stripe_inbox_inbound`).
pub use stripe_inbox_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`stripe_inbox_outbound`).
pub use stripe_inbox_outbound as outbound;

pub use stripe_inbox_core::telemetry;
