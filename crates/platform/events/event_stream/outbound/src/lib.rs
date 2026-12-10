#![deny(missing_docs)]
//! Outbound adapters for the event stream core's ports.

/// Entity accessors from `entity_access`.
pub mod entity_access;
/// Team membership from MacroDB.
pub mod pg_teams;
/// Concurrent-stream leases.
pub mod stream_limiter;
