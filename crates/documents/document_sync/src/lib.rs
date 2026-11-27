//! Facade over the split `document_sync` crates, kept so imports such as
//! `document_sync::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `document_sync_core`: the domain: models, ports and services. No I/O.
//! - `document_sync_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

/// The domain: models, ports and services. No I/O (`document_sync_core`).
pub use document_sync_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`document_sync_inbound`).
#[cfg(feature = "inbound")]
pub use document_sync_inbound as inbound;
