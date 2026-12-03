#![deny(missing_docs)]
//! The `roles_and_permissions` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `roles_and_permissions_core`: the domain: models, ports and services. No I/O.
//! - `roles_and_permissions_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Contains the domain for handling roles and permissions for users.
pub use roles_and_permissions_core as domain;

/// Contains the outbound logic for roles and permissions
#[cfg(feature = "outbound")]
pub use roles_and_permissions_outbound as outbound;
