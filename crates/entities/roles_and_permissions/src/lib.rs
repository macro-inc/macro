#![deny(missing_docs)]
//! Facade over the split `roles_and_permissions` crates, kept so imports such as
//! `roles_and_permissions::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `roles_and_permissions_core`: the domain: models, ports and services. No I/O.
//! - `roles_and_permissions_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Contains the domain for handling roles and permissions for users.
pub use roles_and_permissions_core as domain;

/// Contains the outbound logic for roles and permissions
#[cfg(feature = "outbound")]
pub use roles_and_permissions_outbound as outbound;
