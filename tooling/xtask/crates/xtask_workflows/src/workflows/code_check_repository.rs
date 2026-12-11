//! `repository checks` — `checks/run.py`, the repository rules written as
//! Python scripts in `checks/checks/` (see `checks/README.md`), generated into
//! `code_check_repository.yml`. `PR CI` calls it on every run, with no path
//! filter, and `CI gate` reads the call's result.
//!
//! The job also hands `run.py` the pull request, for the checks that read it
//! rather than the tree (`postmortem_for_fix.py`): `PR_TITLE`, `PR_NUMBER`, and
//! `PR_BASE`, the first parent of the merge commit `PR CI` checks out, which is
//! the base the PR's changes are diffed against, so the job needs no API
//! token. The title reaches the script through an env var, never interpolated
//! into shell code. Dependabot PRs get no title, so the PR checks pass for them.
//!
//! `posthog_feature_flags.py` checks every key in
//! `feature-flags.json` exists in PostHog and fails in CI without a key: the job passes it
//! `DOPPLER_TOKEN`, and the script reads the PostHog key from Doppler with it.
//! Dependabot PRs get no secrets, so that comparison is skipped for them.

use gh_workflow::expr::typed::{Str, github};
use gh_workflow::{
    Event, Job, Level, Permissions, Step, Workflow, WorkflowCall, WorkflowCallSecret,
};

use crate::workflows::{runners, steps, vars};

/// Build the workflow.
pub fn code_check_repository() -> Workflow {
    Workflow::new("repository checks")
        // Read-only: the workflow only checks out code and runs scripts.
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(
            Event::default().workflow_call(WorkflowCall::default().add_secret(
                vars::DOPPLER_TOKEN.0,
                WorkflowCallSecret::default().description(
                    "Reads the PostHog key that posthog_feature_flags.py compares flags with.",
                ),
            )),
        )
        .add_job("checks", checks())
}

/// The checks use only the Python standard library, so the job needs no Nix
/// dev shell: the runner's `python3` is enough.
fn checks() -> Job {
    Job::default()
        .timeout_minutes(10u32)
        .name("Python checks")
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .add_env(("PR_NUMBER", github().event::<Str>("pull_request.number")))
        .add_env(("PR_TITLE", github().event::<Str>("pull_request.title")))
        .add_env((
            "PR_AUTHOR",
            github().event::<Str>("pull_request.user.login"),
        ))
        .add_env(("PR_BASE", "HEAD^1"))
        // Depth 2 holds the merge commit and its first parent, the base.
        .add_step(steps::checkout_action(false, false).fetch_depth(2).step())
        .add_step(
            Step::new("Run checks")
                .run(concat!(
                    "if [ \"$PR_AUTHOR\" = \"dependabot[bot]\" ]; then unset PR_TITLE; fi\n",
                    "python3 checks/run.py\n",
                ))
                .shell("bash")
                .add_env(("DOPPLER_TOKEN", vars::DOPPLER_TOKEN)),
        )
}
