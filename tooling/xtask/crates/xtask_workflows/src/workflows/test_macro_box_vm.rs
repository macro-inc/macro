//! `Macro box VM tests` — the Macro computer guest's NixOS checks, booted in
//! QEMU with KVM: the person and agent roles (`macro-box`), the teammate guest
//! daemon (`macro-box-guest`), the teammate's Home Manager, the desktop, a
//! Firecracker restore, and the guest's quicker checks. They boot the image's
//! real systemd units, so a unit's sandbox refusing a syscall the code makes
//! fails here instead of on a dev computer.
//!
//! Runs on pull requests that touch the guest, its daemons or the host side
//! that talks to them, and on demand. A PR job: no secrets, and its own `/nix`
//! volume (the PR nix checks'), never the image rollout's.

use gh_workflow::{Event, Job, Level, Permissions, Step, Workflow, WorkflowCall, WorkflowDispatch};
use xtask_paths::RepoGlob;

use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// Files whose change makes `PR CI` call this workflow.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("nix/macro-box/**"),
    xtask_paths::repo_glob!("nix/cloud-storage.nix"),
    xtask_paths::repo_glob!("tooling/teammates_admin/**"),
    xtask_paths::repo_glob!("crates/ai/teammates/teammate_guest_protocol/**"),
    xtask_paths::repo_glob!("crates/ai/teammates/harnessd/**"),
    xtask_paths::repo_glob!("crates/ai/teammates/harnessd_protocol/**"),
    xtask_paths::repo_glob!("crates/ai/teammates/hosted_runtimes/**"),
    xtask_paths::repo_glob!("services/agent_harness_service/src/computers/**"),
    xtask_paths::repo_glob!(".github/workflows/test_macro_box_vm.yml"),
];

/// The checks it builds: the VM tests, then the guest's quicker checks.
pub const CHECKS: &[&str] = &[
    "macro-box",
    "macro-box-guest",
    "macro-box-home",
    "macro-box-desktop",
    "macro-box-firecracker-restore",
    "macro-box-boot",
    "macro-box-agent-mode",
    "macro-box-agent-xgate",
    "macro-box-agent-cdpgate",
    "macro-box-claude-wrapper",
    "macro-box-claude-agent-acp",
];

/// Build the workflow.
pub fn test_macro_box_vm() -> Workflow {
    Workflow::new("Macro box VM tests")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .workflow_dispatch(WorkflowDispatch::default())
            .workflow_call(WorkflowCall::default()))
        .add_job("vm-tests", vm_tests())
}

fn vm_tests() -> Job {
    let targets = CHECKS
        .iter()
        .map(|check| format!(".#checks.x86_64-linux.{check}"))
        .collect::<Vec<_>>()
        .join(" ");
    Job::default()
        .name("macro box VM tests")
        // A cold /nix volume builds the guest's closure from source.
        .timeout_minutes(240u32)
        // The image rollout builds disk images with KVM on this profile.
        .runs_on(runners::Runner::Mid.with_cache_tag(vars::NIX_CHECKS_CACHE_TAG))
        .add_step(steps::checkout(false, false))
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix())
        .add_step(
            Step::new("Boot the guest's checks")
                .run(include_str!("scripts/test_macro_box_vm.sh"))
                .shell("bash")
                .add_env(("CHECKS", targets)),
        )
        .add_step(steps::teardown_nix())
}
