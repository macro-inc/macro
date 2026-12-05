#![deny(missing_docs)]
//! Part of `system_status`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for the system status crate.

#[cfg(feature = "connection_gateway")]
pub mod connection_gateway_broadcaster;

#[cfg(feature = "postgres")]
pub mod pg_system_status_repo;
