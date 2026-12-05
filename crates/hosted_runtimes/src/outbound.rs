//! Adapters for the computer ports.

#[cfg(feature = "outbound")]
pub mod configured_fleet;
#[cfg(feature = "outbound")]
pub mod docker_fleet;
#[cfg(feature = "outbound")]
pub mod firecracker_fleet;
#[cfg(feature = "outbound")]
pub mod guest_runtime_update;
#[cfg(feature = "outbound")]
pub mod host_fleets;
#[cfg(feature = "outbound")]
pub mod pg;
#[cfg(feature = "outbound")]
pub mod pg_sign_ins;
#[cfg(feature = "outbound")]
pub mod rollout_allowlist;
#[cfg(feature = "release-bucket")]
pub mod runtime_release_bucket;
#[cfg(feature = "outbound")]
pub mod runtime_release_catalog;
#[cfg(feature = "outbound")]
mod stderr_tail;
