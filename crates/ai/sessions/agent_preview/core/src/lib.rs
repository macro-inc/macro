#![deny(missing_docs)]
//! Leased, entity-authorized live previews over stock OpenSSH reverse forwarding.
//!
//! Preview leases and authorization.

mod ids;
/// Capabilities supplied by the application composition root.
pub mod ports;
mod service;
pub use ids::PreviewId;
pub use service::*;

/// Shared metadata and fenced ownership ports.
pub mod storage;

#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
#[allow(missing_docs)]
pub mod testing;
