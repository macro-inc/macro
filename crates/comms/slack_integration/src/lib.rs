#![deny(missing_docs)]
//! Facade over the split `slack_integration` crates, kept so imports such as
//! `slack_integration::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `slack_integration_core`: the domain: models, ports and services. No I/O.
//! - `slack_integration_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `slack_integration_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`slack_integration_core`).
pub use slack_integration_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`slack_integration_inbound`).
#[cfg(any(feature = "inbound", feature = "worker"))]
pub use slack_integration_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`slack_integration_outbound`).
#[cfg(feature = "outbound")]
pub use slack_integration_outbound as outbound;
