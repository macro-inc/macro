//! `check teammate runtime version` — guards the teammate's template
//! contract. When a PR changes the starter template's dependency fields or
//! `packages/teammate`'s `muppetApi`, it must raise `packages/teammate`'s
//! major, since agents on the old contract can't take the new runtime; the
//! version must stay plain major.minor.patch. Ordinary runtime changes pass:
//! [`super::teammate_runtime_release`] numbers their patches on `main`.
//! Reads the two package.json files at the merge commit and its base
//! (`scripts/teammate_runtime_version.ts`). Generated into
//! `check_teammate_runtime_version.yml`.

use gh_workflow::{Event, Job, Level, Permissions, Step, Workflow, WorkflowCall};
use xtask_paths::RepoGlob;

use crate::workflows::{runners, steps};

#[cfg(test)]
mod test;

/// Files whose change makes `PR CI` call this workflow.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("packages/teammate/package.json"),
    xtask_paths::repo_glob!("packages/starter-agent/package.json"),
    xtask_paths::repo_glob!(".github/workflows/check_teammate_runtime_version.yml"),
];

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
    Job::default()
        .timeout_minutes(10u32)
        .name("teammate runtime version")
        .runs_on(runners::Runner::Small.to_string())
        // `PR CI` checks out the PR's merge commit, whose first parent is the
        // base.
        .add_step(steps::checkout_action(false, false).fetch_depth(2).step())
        .add_step(
            Step::new("Check the teammate version against the template contract")
                .run(steps::node_script(include_str!(
                    "scripts/teammate_runtime_version.ts"
                )))
                .shell("bash")
                .add_env(("BASE_REV", "HEAD^1")),
        )
}
