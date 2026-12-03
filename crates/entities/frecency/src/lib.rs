#![deny(missing_docs)]
//! The `frecency` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! `frecency_core` for models, ports and services, `frecency_outbound` for
//! adapters, and `frecency_inbound` for the polling worker.

/// Models, ports and services (`frecency_core`).
pub use frecency_core as domain;

/// The polling aggregation worker (`frecency_inbound`).
#[cfg(feature = "inbound")]
pub use frecency_inbound as inbound;

/// Storage, mock and clock adapters (`frecency_outbound`).
#[cfg(feature = "outbound")]
pub use frecency_outbound as outbound;
