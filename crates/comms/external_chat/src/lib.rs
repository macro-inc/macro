#![deny(missing_docs)]
//! Facade over the split `external_chat` crates, kept so imports such as
//! `external_chat::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `external_chat_core`: the domain: models, ports and services. No I/O.
//! - `external_chat_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `external_chat_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Models, ports and use cases.
pub use external_chat_core as domain;

/// DSS HTTP routes.
#[cfg(feature = "inbound")]
pub use external_chat_inbound as inbound;

/// Postgres adapters.
#[cfg(feature = "outbound")]
pub use external_chat_outbound as outbound;

/// `NOTIFY` channels and payloads DSS listens on.
#[cfg(any(feature = "outbound"))]
pub use external_chat_outbound::signals;
