//! `check teammate broadcasts` — the pull request half of
//! [`super::teammate_broadcast`]: against the merge commit's base,
//! `teammates/broadcasts/` may only gain files, and each must be a valid
//! broadcast, so a bad file fails before its merge would send it. It sends
//! nothing and reads no secrets. Generated into
//! `check_teammate_broadcasts.yml`; `PR CI` calls it when [`PATHS`] change.

use gh_workflow::{Event, Job, Level, Permissions, Step, Workflow, WorkflowCall};
use xtask_paths::RepoGlob;

use crate::workflows::{runners, steps};

/// Files whose change makes `PR CI` call this workflow. The script is
/// embedded in the workflow file, so a change to it changes that file.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("teammates/broadcasts/**"),
    xtask_paths::repo_glob!(".github/workflows/check_teammate_broadcasts.yml"),
];

/// Build the workflow.
pub fn check_teammate_broadcasts() -> Workflow {
    Workflow::new("check teammate broadcasts")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_call(WorkflowCall::default()))
        .add_job("check-teammate-broadcasts", check())
}

fn check() -> Job {
    Job::default()
        .timeout_minutes(10u32)
        .name("teammate broadcasts")
        .runs_on(runners::Runner::Small.to_string())
        // `PR CI` checks out the PR's merge commit, whose first parent is the
        // base.
        .add_step(steps::checkout_action(false, false).fetch_depth(2).step())
        .add_step(
            Step::new("Check the new broadcast files")
                .run(steps::node_script_calling(
                    include_str!("scripts/teammate_broadcast.ts"),
                    "checkPullRequest",
                ))
                .shell("bash")
                .add_env(("BASE_REV", "HEAD^1")),
        )
}
