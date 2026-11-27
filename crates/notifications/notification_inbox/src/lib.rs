#![deny(missing_docs)]
//! Facade over the split `notification_inbox` crates, kept so imports such as
//! `notification_inbox::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `notification_inbox_core`: the domain: models, ports and services. No direct adapter I/O.
//! - `notification_inbox_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No direct adapter I/O (`notification_inbox_core`).
pub use notification_inbox_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`notification_inbox_outbound`).
#[cfg(feature = "outbound")]
pub use notification_inbox_outbound as outbound;
