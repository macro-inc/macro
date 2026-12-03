#![deny(missing_docs)]
//! The `databases` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `databases_core`: the domain: models, ports and services. No I/O.
//! - `databases_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `databases_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`databases_core`).
pub use databases_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`databases_inbound`).
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use databases_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`databases_outbound`).
#[cfg(feature = "outbound")]
pub use databases_outbound as outbound;

#[cfg(all(feature = "postgres", feature = "outbound"))]
pub use databases_outbound::wiring;

/// The one-off backfill of formula columns' stored cells.
#[cfg(all(feature = "postgres", feature = "outbound"))]
pub use databases_outbound::backfill;
