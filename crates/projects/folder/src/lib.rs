#![deny(missing_docs)]
//! Facade over the split `folder` crates, kept so imports such as
//! `folder::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `folder_core`: the domain: models, ports and services. No I/O.
//! - `folder_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `folder_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`folder_core`).
pub use folder_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`folder_inbound`).
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use folder_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`folder_outbound`).
#[cfg(feature = "outbound")]
pub use folder_outbound as outbound;
