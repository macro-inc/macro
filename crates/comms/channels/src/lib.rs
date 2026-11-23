#![deny(missing_docs)]
//! Facade over the split `channels` crates, kept so imports such as
//! `channels::domain::...` keep working. New code should depend on the layer it
//! needs:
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
