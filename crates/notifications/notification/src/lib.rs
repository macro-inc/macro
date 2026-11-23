#![deny(missing_docs)]
//! Facade over the split `notification` crates, kept so imports such as
//! `notification::domain::...` keep working. New code should depend on the layer it
//! needs:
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
