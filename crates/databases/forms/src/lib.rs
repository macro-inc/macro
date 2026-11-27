#![deny(missing_docs)]
//! Facade over the split `forms` crates, kept so imports such as
//! `forms::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `forms_core`: the domain: models, ports and services. No I/O.
//! - `forms_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `forms_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`forms_core`).
pub use forms_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`forms_inbound`).
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use forms_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`forms_outbound`).
#[cfg(feature = "outbound")]
pub use forms_outbound as outbound;

#[cfg(all(feature = "postgres", feature = "static_files", feature = "outbound"))]
pub use forms_outbound::wiring;
