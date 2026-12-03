#![deny(missing_docs)]
//! The `contacts` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! `contacts_core` for models, ports and the service, `contacts_inbound` for
//! HTTP and the SQS worker, and `contacts_outbound` for the Postgres, SQS and
//! connection gateway adapters.

/// Models, ports and the domain service (`contacts_core`).
pub use contacts_core as domain;

/// HTTP handlers and the SQS worker (`contacts_inbound`).
#[cfg(feature = "axum")]
pub use contacts_inbound as inbound;

/// Postgres, SQS and connection gateway adapters (`contacts_outbound`).
#[cfg(feature = "outbound")]
pub use contacts_outbound as outbound;
