#![deny(missing_docs)]
//! The `entity_access` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
