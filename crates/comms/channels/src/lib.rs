#![deny(missing_docs)]
//! The `channels` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `channels_core`: the domain: models, ports and services. No I/O.

/// Domain layer: models, ports, and service.
pub use channels_core as domain;

/// Conversions into the Soup wire models.
#[cfg(feature = "list")]
pub use channels_core::soup;

/// The inbound adapters.
#[cfg(feature = "inbound")]
pub use channels_inbound as inbound;

/// The outbound adapters.
#[cfg(feature = "outbound")]
pub use channels_outbound as outbound;
