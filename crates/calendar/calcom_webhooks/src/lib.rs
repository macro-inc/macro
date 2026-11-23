#![deny(missing_docs)]
//! Facade over the split `calcom_webhooks` crates, kept so imports such as
//! `calcom_webhooks::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `calcom_webhooks_core`: the domain: models, ports and services. No I/O.
//! - `calcom_webhooks_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `calcom_webhooks_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain layer: models, ports, and the webhook service.
pub use calcom_webhooks_core as domain;

/// Inbound adapters (HTTP router for cal.com webhooks).
#[cfg(feature = "axum")]
pub use calcom_webhooks_inbound as inbound;

/// Outbound adapters (analytics sinks).
#[cfg(feature = "outbound")]
pub use calcom_webhooks_outbound as outbound;
