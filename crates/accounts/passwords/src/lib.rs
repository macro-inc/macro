#![deny(missing_docs)]
//! Facade over the split `passwords` crates, kept so imports such as
//! `passwords::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `passwords_core`: the domain: models, ports and services. No I/O.
//! - `passwords_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `passwords_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`passwords_core`).
pub use passwords_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`passwords_inbound`).
pub use passwords_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`passwords_outbound`).
pub use passwords_outbound as outbound;
