#![deny(missing_docs)]
#![doc = include_str!("../README.md")]
//! The `webhook` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `webhook_core`: the domain: models, ports and services. No I/O.
//! - `webhook_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `webhook_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain models, ports, and services.
pub use webhook_core as domain;

#[cfg(any(feature = "inbound", feature = "consumer", feature = "worker"))]
/// HTTP, Kafka consumer, and queue worker adapters.
pub use webhook_inbound as inbound;

#[cfg(any(feature = "outbound", feature = "stream"))]
/// Postgres, HTTP, and Kafka stream adapters.
pub use webhook_outbound as outbound;

/// Broker topics shared by every webhook consumption path.
#[cfg(all(
    any(feature = "consumer", feature = "stream"),
    any(feature = "inbound", feature = "consumer", feature = "worker")
))]
pub use webhook_inbound::topics;
