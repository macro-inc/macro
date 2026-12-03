#![deny(missing_docs)]
// The end-to-end test's future, over the real databases service, is deep.
#![cfg_attr(test, recursion_limit = "256")]
//! The `database_webhooks` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
//! - `database_webhooks_core`: the domain: models, ports and services. No I/O.
//! - `database_webhooks_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `database_webhooks_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`database_webhooks_core`).
pub use database_webhooks_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`database_webhooks_inbound`).
#[cfg(feature = "inbound")]
pub use database_webhooks_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`database_webhooks_outbound`).
#[cfg(feature = "postgres")]
pub use database_webhooks_outbound as outbound;

#[cfg(feature = "postgres")]
pub use database_webhooks_outbound::wiring;
