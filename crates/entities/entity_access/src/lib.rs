#![deny(missing_docs)]
//! Facade over the split `entity_access` crates, kept so imports such as
//! `entity_access::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `entity_access_core`: the domain: models, ports and services. No I/O.
//! - `entity_access_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

/// The domain: models, ports and services. No I/O (`entity_access_core`).
pub use entity_access_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`entity_access_inbound`).
#[cfg(feature = "inbound")]
pub use entity_access_inbound as inbound;

/// The outbound adapters.
#[cfg(feature = "outbound")]
pub use entity_access_outbound as outbound;
