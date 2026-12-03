#![deny(missing_docs)]
//! The `import_hubspot` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `import_hubspot_core`: the domain: models, ports and services. No I/O.
//! - `import_hubspot_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The portal's typed objects and the read port.
pub use import_hubspot_core as domain;

/// The fixed reads through a user's connected HubSpot.
pub use import_hubspot_outbound as outbound;
