#![deny(missing_docs)]
//! Part of `hosted_runtimes`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Adapters for the computer ports.

pub mod configured_fleet;
pub mod docker_fleet;
pub mod firecracker_fleet;
pub mod host_fleets;
pub mod pg;
pub mod pg_sign_ins;
pub mod rollout_allowlist;
pub mod runtime_release_catalog;
mod stderr_tail;
