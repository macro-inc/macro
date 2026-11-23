#![deny(missing_docs)]
//! Entity access management models, repository ports, and service orchestration.
//!
//! The service validates supported entity kinds before delegating lifecycle
//! changes to the repository. PostgreSQL transactions and grant propagation
//! live in `entity_access_management_outbound`.

pub mod models;

#[cfg(feature = "ports")]
pub mod ports;

#[cfg(feature = "ports")]
pub mod service;
