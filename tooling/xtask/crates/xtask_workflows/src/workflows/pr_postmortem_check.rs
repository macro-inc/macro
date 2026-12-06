//! `PR Postmortem Check` — fails a PR titled `fix...` that adds no postmortem
//! named with its number under `postmortems/`. The rule is
//! `checks/checks/python/postmortem_for_fix.py`, which passes outside a pull request.
//!
//! It runs on `edited` too, so retitling a PR re-runs the check, which the
//! label-requested `PR CI` would not. The title reaches the script through an
//! env var, never interpolated into shell code; the changed files come from the
//! PR API as one JSON string per line, written to a file the script reads
//! through `PR_FILES_PATH` (a large PR's list exceeds what an environment
//! variable can hold), and the checkout holds only `checks/`. Dependabot PRs are skipped.

use gh_workflow::expr::typed::{Str, github};
use gh_workflow::{Event, Job, Level, Permissions, PullRequest, PullRequestType, Step, Workflow};

use crate::workflows::{runners, steps};

/// Build the workflow.
pub fn pr_postmortem_check() -> Workflow {
    Workflow::new("PR Postmortem Check")
        .on(Event::default().pull_request(
            PullRequest::default()
                .add_type(PullRequestType::Opened)
                .add_type(PullRequestType::Edited)
                .add_type(PullRequestType::Reopened)
                .add_type(PullRequestType::Synchronize),
        ))
        .add_job("check", check_job())
}

fn check_job() -> Job {
    Job::default()
        .name("A fix PR adds its postmortem")
        .cond(
            github()
                .event::<Str>("pull_request.user.login")
                .ne("dependabot[bot]"),
        )
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .timeout_minutes(5u32)
        .permissions(
            Permissions::default()
                .contents(Level::Read)
                .pull_requests(Level::Read),
        )
        .add_env(("GH_TOKEN", github().token()))
        .add_env(("GH_REPO", github().repository()))
        .add_env(("PR_NUMBER", github().event::<Str>("pull_request.number")))
        .add_env(("PR_TITLE", github().event::<Str>("pull_request.title")))
        .add_step(
            steps::checkout_action(false, false)
                .sparse_checkout("checks/")
                .step(),
        )
        .add_step(
            Step::new("Check for the postmortem")
                .run(concat!(
                    "gh api \"repos/$GH_REPO/pulls/$PR_NUMBER/files\" --paginate \\\n",
                    "  --jq '.[] | select(.status != \"removed\") | .filename | @json' \\\n",
                    "  > \"$RUNNER_TEMP/pr-files.txt\"\n",
                    "export PR_FILES_PATH=\"$RUNNER_TEMP/pr-files.txt\"\n",
                    "python3 checks/checks/python/postmortem_for_fix.py\n",
                ))
                .shell("bash"),
        )
}
