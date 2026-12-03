#![deny(missing_docs)]
//! The `calcom_webhooks` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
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
