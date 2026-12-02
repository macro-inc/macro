#![deny(missing_docs)]
//! Facade over the split `dictation` crates, kept so imports such as
//! `dictation::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `dictation_core`: the domain: models, ports and services. No I/O.
//! - `dictation_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `dictation_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`dictation_core`).
pub use dictation_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`dictation_inbound`).
#[cfg(feature = "inbound")]
pub use dictation_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`dictation_outbound`).
#[cfg(feature = "outbound")]
pub use dictation_outbound as outbound;
