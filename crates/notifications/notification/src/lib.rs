#![deny(missing_docs)]
//! The `notification` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `notification_core`: the domain: models, ports and services. No I/O.

/// Domain layer containing core business logic, models, and port definitions.
pub use notification_core as domain;

/// W3C trace context carried across the ingress queue.
#[doc(hidden)]
pub use notification_core::trace_context;

/// The inbound adapters.
#[cfg(feature = "inbound")]
pub use notification_inbound as inbound;

/// The outbound adapters.
#[cfg(feature = "outbound")]
pub use notification_outbound as outbound;
