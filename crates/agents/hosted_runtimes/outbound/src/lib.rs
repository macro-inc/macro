#![deny(missing_docs)]
//! Part of `hosted_runtimes`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Adapters for the computer ports.

#[cfg(feature = "fleet")]
pub mod configured_fleet;
#[cfg(feature = "fleet")]
pub mod docker_fleet;
#[cfg(feature = "fleet")]
pub mod firecracker_fleet;
#[cfg(feature = "fleet")]
pub mod guest_runtime_update;
#[cfg(feature = "fleet")]
pub mod host_fleets;
#[cfg(feature = "fleet")]
pub mod pg;
#[cfg(feature = "fleet")]
pub mod pg_sign_ins;
#[cfg(feature = "fleet")]
pub mod rollout_allowlist;
#[cfg(feature = "release-bucket")]
pub mod runtime_release_bucket;
#[cfg(feature = "fleet")]
pub mod runtime_release_catalog;
#[cfg(feature = "fleet")]
mod stderr_tail;
