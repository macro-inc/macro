#![deny(missing_docs)]
//! The `whatsapp_linked` family: re-exports its layers as `domain`, `inbound`
//! and `outbound`. Depend on a layer crate directly when you need only one:
//! - `whatsapp_linked_core`: the domain: models, ports and services. No I/O.
//! - `whatsapp_linked_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `whatsapp_linked_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Models, ports and use cases.
pub use whatsapp_linked_core as domain;

/// DSS HTTP routes.
#[cfg(feature = "inbound")]
pub use whatsapp_linked_inbound as inbound;

/// Postgres adapters.
#[cfg(feature = "outbound")]
pub use whatsapp_linked_outbound as outbound;

/// `NOTIFY` channels between DSS and the session service.
pub use whatsapp_linked_core::signals;
