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

/// The root command that restarts a computer's daemon: macrod on a
/// person's computer, the teammate guest daemon on an agent's (the image's
/// unit names, `nix/macro-box`).
#[cfg(feature = "fleet")]
pub(crate) fn daemon_restart(
    role: hosted_runtimes_core::enrollment::ComputerRole,
) -> [&'static str; 3] {
    use hosted_runtimes_core::enrollment::ComputerRole;
    let unit = match role {
        ComputerRole::Person => "macrod.service",
        ComputerRole::Agent => "teammate-guest.service",
    };
    ["systemctl", "restart", unit]
}

/// The root command that restarts a running guest's enrollment after it was
/// replaced: `macrod enroll` and macrod on a person's computer, the teammate
/// guest daemon (which claims at start) on an agent's.
#[cfg(feature = "fleet")]
pub(crate) fn enrollment_restart(
    role: hosted_runtimes_core::enrollment::ComputerRole,
) -> &'static [&'static str] {
    use hosted_runtimes_core::enrollment::ComputerRole;
    match role {
        ComputerRole::Person => &[
            "systemctl",
            "restart",
            "macrod-enroll.service",
            "macrod.service",
        ],
        ComputerRole::Agent => &["systemctl", "restart", "teammate-guest.service"],
    }
}
