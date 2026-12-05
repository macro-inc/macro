//! Outbound adapters.

/// Entity accessors from `entity_access`.
#[cfg(feature = "outbound")]
pub mod entity_access;
/// Team membership from MacroDB.
#[cfg(feature = "outbound")]
pub mod pg_teams;
/// The `public-event-stream` flag.
#[cfg(feature = "outbound")]
pub mod preview_flag;
/// Concurrent-stream leases.
#[cfg(feature = "outbound")]
pub mod stream_limiter;
