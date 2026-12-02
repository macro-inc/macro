#![deny(missing_docs)]
//! Facade over the split `reminders` crates, kept so imports such as
//! `reminders::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `reminders_core`: the domain: models, ports and services. No I/O.
//! - `reminders_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `reminders_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`reminders_core`).
pub use reminders_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`reminders_inbound`).
#[cfg(any(feature = "inbound", feature = "dispatch"))]
pub use reminders_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`reminders_outbound`).
#[cfg(feature = "outbound")]
pub use reminders_outbound as outbound;
