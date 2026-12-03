#![deny(missing_docs)]
//! The `stripe_inbox` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
