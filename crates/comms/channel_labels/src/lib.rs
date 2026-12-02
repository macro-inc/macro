#![deny(missing_docs)]
//! Facade over the split `channel_labels` crates, kept so imports such as
//! `channel_labels::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `channel_labels_core`: the domain: models, ports and services. No I/O.
//! - `channel_labels_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `channel_labels_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`channel_labels_core`).
pub use channel_labels_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`channel_labels_inbound`).
#[cfg(feature = "inbound")]
pub use channel_labels_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`channel_labels_outbound`).
#[cfg(feature = "outbound")]
pub use channel_labels_outbound as outbound;
