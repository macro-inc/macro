#![deny(missing_docs)]
//! In-place message segment translation with authenticated HTTP and Redis adapters.

/// Translation policy and ports.
pub mod domain;
/// Authenticated HTTP interface.
pub mod inbound;
/// Provider and cache implementations.
pub mod outbound;
