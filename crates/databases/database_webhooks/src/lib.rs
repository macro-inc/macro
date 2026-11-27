#![deny(missing_docs)]
// The end-to-end test's future, over the real databases service, is deep.
#![cfg_attr(test, recursion_limit = "256")]
//! Facade over the split `database_webhooks` crates, kept so imports such as
//! `database_webhooks::domain::...` keep working. New code should depend on the layer it
//! needs:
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

#[cfg(all(feature = "postgres", any(feature = "postgres")))]
pub use database_webhooks_outbound::wiring;
