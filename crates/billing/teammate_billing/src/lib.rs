#![deny(missing_docs)]
//! Facade over the split `teammate_billing` crates, kept so imports such as
//! `teammate_billing::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `teammate_billing_core`: the domain: models, ports and services. No I/O.
//! - `teammate_billing_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`teammate_billing_core`).
pub use teammate_billing_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`teammate_billing_outbound`).
#[cfg(feature = "outbound")]
pub use teammate_billing_outbound as outbound;
