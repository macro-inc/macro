#![deny(missing_docs)]
//! Facade over the split `import_hubspot` crates, kept so imports such as
//! `import_hubspot::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `import_hubspot_core`: the domain: models, ports and services. No I/O.
//! - `import_hubspot_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The portal's typed objects and the read port.
pub use import_hubspot_core as domain;

/// The fixed reads through a user's connected HubSpot.
pub use import_hubspot_outbound as outbound;
