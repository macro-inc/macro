//! The `email` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `email_core`: the domain: models, ports and services. No I/O.
//! - `email_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `email_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`email_core`).
pub use email_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`email_inbound`).
#[cfg(feature = "inbound")]
pub use email_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`email_outbound`).
#[cfg(any(feature = "outbound", feature = "http_client", feature = "s3"))]
pub use email_outbound as outbound;

/// Conversions into the Soup wire models.
/// Conversions from email models into their Soup wire shapes (`email_core::soup`).
pub use email_core::soup;

pub use email_core::trace_context;
