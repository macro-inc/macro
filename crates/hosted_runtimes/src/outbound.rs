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

/// The root command that restarts a computer's daemon: macrod on a
/// person's computer, the teammate guest daemon on an agent's (the image's
/// unit names, `nix/macro-box`).
#[cfg(feature = "outbound")]
pub(crate) fn daemon_restart(role: crate::domain::enrollment::ComputerRole) -> [&'static str; 3] {
    use crate::domain::enrollment::ComputerRole;
    let unit = match role {
        ComputerRole::Person => "macrod.service",
        ComputerRole::Agent => "teammate-guest.service",
    };
    ["systemctl", "restart", unit]
}
