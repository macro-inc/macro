#![deny(missing_docs)]
//! Connection models, ports, and recipient-filtering service.
//!
//! This core contains no direct adapter I/O. The service resolves recipients
//! through the entity-access core port and delivers through `ConnectionGateway`.
//! The gateway client implementation lives in `connection_outbound`; this
//! family has no inbound adapter. Existing transitive dependencies are retained.

pub mod models;

#[cfg(feature = "ports")]
pub mod ports;

#[cfg(feature = "ports")]
pub mod service;
