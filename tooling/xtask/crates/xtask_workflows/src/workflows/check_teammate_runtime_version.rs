//! `check teammate runtime version` — a PR that changes the agent teammate
//! runtime must raise `packages/teammate`'s version, so the
//! [`super::teammate_runtime_release`] on `main` publishes it as a new
//! release instead of finding its version taken. A change to the template's
//! dependencies must raise the major. The check evaluates
//! `.#macro-agent-runtime`'s derivation at the PR's merge commit and at its
//! base and builds nothing (`scripts/teammate_runtime_version.ts`).
//! Generated into `check_teammate_runtime_version.yml`.

use gh_workflow::{Event, Job, Level, Permissions, Step, Workflow, WorkflowCall};
use xtask_paths::RepoGlob;

use crate::workflows::teammate_runtime_release::{RUNTIME_PATHS, runtime_paths};
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// Files whose change makes `PR CI` call this workflow.
pub const PATHS: &[RepoGlob<'static>] =
    runtime_paths!(".github/workflows/check_teammate_runtime_version.yml");

/// Build the workflow.
pub fn check_teammate_runtime_version() -> Workflow {
    Workflow::new("check teammate runtime version")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_call(WorkflowCall::default()))
        .add_job("check-teammate-runtime-version", check())
}

fn check() -> Job {
    let runtime_paths: Vec<&str> = RUNTIME_PATHS.iter().map(|path| path.as_str()).collect();
    Job::default()
        .timeout_minutes(20u32)
        .name("teammate runtime version")
        .runs_on(runners::Runner::Small.with_cache_tag(vars::NIX_CHECKS_CACHE_TAG))
        // `PR CI` checks out the PR's merge commit, whose first parent is the
        // base.
        .add_step(steps::checkout_action(false, false).fetch_depth(2).step())
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix())
        .add_step(
            Step::new("Check the teammate version against the runtime change")
                .run(steps::node_script(include_str!(
                    "scripts/teammate_runtime_version.ts"
                )))
                .shell("bash")
                .add_env(("BASE_REV", "HEAD^1"))
                .add_env(("RUNTIME_PATHS", runtime_paths.join("\n"))),
        )
        .add_step(steps::teardown_nix())
}
