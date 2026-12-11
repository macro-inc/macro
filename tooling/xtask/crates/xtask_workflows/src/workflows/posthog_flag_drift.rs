//! `PostHog flag drift` — hourly on `main`, `posthog_feature_flags.py`
//! checks that every key in `feature-flags.json` is a PostHog flag. PostHog
//! may have more flags; those only print as a note and never fail the run.
//! Generated into `posthog_flag_drift.yml`.
//!
//! The same check runs in every PR's repository checks, but a flag deleted
//! only in PostHog's UI changes no file, so without this run it would first
//! fail some unrelated PR. A failed run posts the missing keys to the Macro
//! Alerts channel.

use gh_workflow::expr::typed::failure;
use gh_workflow::{
    Event, Job, Level, Permissions, Run, Schedule, Step, Workflow, WorkflowDispatch,
};

use crate::workflows::{runners, steps, vars};

/// Where the check's report goes, for the alert.
const REPORT: &str = "$RUNNER_TEMP/posthog-flag-drift.txt";

/// Build the workflow.
pub fn posthog_flag_drift() -> Workflow {
    Workflow::new("PostHog flag drift")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .add_schedule(Schedule::new("17 * * * *"))
            .workflow_dispatch(WorkflowDispatch::default()))
        .add_job("compare", compare_job())
}

fn compare_job() -> Job {
    Job::default()
        .name("Compare PostHog's flags with feature-flags.json")
        .timeout_minutes(5u32)
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .add_step(steps::checkout_action(false, false).step())
        .add_step(
            Step::new("Check declared flags exist in PostHog")
                .run(format!(
                    "set -o pipefail\npython3 checks/checks/python/posthog_feature_flags.py | tee \"{REPORT}\"\n"
                ))
                .shell("bash")
                // `CI` makes a missing key a failure, not a skip.
                .add_env(("CI", "true"))
                .add_env(("DOPPLER_TOKEN", vars::DOPPLER_TOKEN)),
        )
        .add_step(alert())
}

/// Post the declared keys PostHog lacks to the Macro Alerts channel.
fn alert() -> Step<Run> {
    steps::post_to_macro_alerts(
        "Post the missing flags to Macro Alerts",
        &format!(
            "report=$(cat \"{REPORT}\" 2>/dev/null || true)\n{}",
            indoc::indoc! {r#"
                run_url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID"
                message="🚨 feature-flags.json on $GITHUB_REF_NAME declares flags PostHog doesn't have. Every declared flag must exist in PostHog (the feature-flags skill): create each in PostHog, off, or remove its declaration.
                $report
                $run_url"
            "#}
        ),
    )
    .if_condition(failure())
}
