#![deny(missing_docs)]
//! The `database_syncs` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
//! - `database_syncs_core`: the domain: models, ports and services. No I/O.
//! - `database_syncs_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `database_syncs_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`database_syncs_core`).
pub use database_syncs_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`database_syncs_inbound`).
#[cfg(feature = "inbound")]
pub use database_syncs_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`database_syncs_outbound`).
#[cfg(feature = "postgres")]
pub use database_syncs_outbound as outbound;

#[cfg(feature = "postgres")]
pub use database_syncs_outbound::wiring;
