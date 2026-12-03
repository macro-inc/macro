#![deny(missing_docs)]
//! The `teammate_billing` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `teammate_billing_core`: the domain: models, ports and services. No I/O.
//! - `teammate_billing_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`teammate_billing_core`).
pub use teammate_billing_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`teammate_billing_outbound`).
#[cfg(feature = "outbound")]
pub use teammate_billing_outbound as outbound;
