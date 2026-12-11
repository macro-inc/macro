//! `Alert native build failures` — posts a native build or store publish
//! that failed in a completed release workflow to the Macro Alerts channel.
//! A `workflow_run` job reports the failure without exposing the Macro bot
//! token to the build runners or checking out code from a pull request.
//!
//! It watches every workflow that builds, releases or publishes the native
//! apps ([`WATCHED_WORKFLOWS`]). `workflow_run` names workflows by their
//! `name:`, and fires only for top-level runs: the reusable DMG and AppImage
//! builds ([`super::build_dmg_on_tag`], [`super::build_appimage_on_tag`])
//! run as jobs of `Build Desktop on Tag`'s run, and
//! [`super::ios_app_store_publish`] as a job of `Deploy Production Release`'s
//! (a manual dispatch of it is a run of its own). So it watches
//! `Deploy Production Release` too, alerting only on its iOS publish job:
//! the other deploy jobs are not native.
//!
//! In every other watched workflow each failed or timed-out job posts. For
//! `Build Desktop on Tag` so does a cancelled job, and a tag's run that was
//! cancelled without a newer run for the tag replacing it: a job that runs
//! out of time cancels the run. Elsewhere a cancelled run was replaced (the
//! release workflows' concurrency groups cancel a superseded run) and posts
//! nothing. [`super::desktop_release_watch`] covers the desktop runs that
//! never end, or never start. PR builds such as `iOS Preview` are not
//! watched: their failures show on the pull request. Runs from other
//! repositories (a fork's PR can add a workflow of any name) never post.
//!
//! It reads the repository variable [`vars::MACRO_BUILD_ALERT_WEBHOOK_URL`]
//! and the secret [`vars::MACRO_BUILD_ALERT_BOT_TOKEN`], a channel-scoped
//! webhook credential for the Alerts channel.

use gh_workflow::expr::typed::{Bool, Expr, Json, Str, from_json, github};
use gh_workflow::{
    Event, Job, Level, Permissions, Run, Step, Workflow, WorkflowRun, WorkflowRunType,
};

use crate::workflows::vars;

#[cfg(test)]
mod test;

/// The desktop workflow ([`super::build_desktop_on_tag`]), whose cancelled
/// jobs and tag runs this alerts on too.
const DESKTOP_WORKFLOW: &str = "Build Desktop on Tag";

/// [`super::release_production`], whose iOS publish job alone this alerts on
/// (the script matches [`super::release_production::PUBLISH_IOS_JOB_NAME`]).
const RELEASE_PRODUCTION_WORKFLOW: &str = "Deploy Production Release";

/// The workflows this alerts on, by their exact `name:` (the tests check
/// each against the workflow it names).
const WATCHED_WORKFLOWS: &[&str] = &[
    DESKTOP_WORKFLOW,
    // super::android_apk_on_release
    "Android APK on Release",
    // super::android_play_release
    "Android Play Release",
    // super::android_play_publish
    "Android Play Publish",
    // super::publish_android_play
    "Publish Android to Google Play",
    // super::ios_app_store_release
    "iOS App Store Release",
    // super::ios_app_store_publish, dispatched by hand
    "iOS App Store Publish",
    RELEASE_PRODUCTION_WORKFLOW,
];

/// Build the workflow.
pub fn alert_native_build_failures() -> Workflow {
    Workflow::new("Alert native build failures")
        .on(Event::default().workflow_run(
            WorkflowRun::default()
                .workflows(
                    WATCHED_WORKFLOWS
                        .iter()
                        .map(|name| (*name).to_owned())
                        .collect::<Vec<_>>(),
                )
                .add_type(WorkflowRunType::Completed),
        ))
        .permissions(Permissions::default().actions(Level::Read))
        .add_job("alert", alert())
}

/// The watched run, from this repository, failed or timed out, or a tag's
/// desktop run was cancelled.
fn failed() -> Expr<Bool> {
    let conclusion = || github().event::<Str>("workflow_run.conclusion");
    let desktop_tag = github()
        .event::<Str>("workflow_run.name")
        .eq(DESKTOP_WORKFLOW)
        .and(github().event::<Str>("workflow_run.event").eq("push"));
    let ours = github()
        .event::<Str>("workflow_run.head_repository.full_name")
        .eq(github().repository());
    ours.and(
        from_json::<Json>(Expr::from(r#"["failure", "timed_out"]"#))
            .contains(conclusion())
            .or(conclusion().eq("cancelled").and(desktop_tag)),
    )
}

fn alert() -> Job {
    Job::default()
        .cond(failed())
        .runs_on("ubuntu-24.04")
        .timeout_minutes(10u32)
        .add_step(notify())
}

fn notify() -> Step<Run> {
    Step::new("Notify Macro Alerts about failed native builds")
        .run(include_str!("scripts/alert_native_build_failures.sh"))
        .shell("bash")
        .add_env(("GH_TOKEN", github().token()))
        .add_env(("SOURCE_RUN_ID", github().event::<Str>("workflow_run.id")))
        .add_env((
            "SOURCE_WORKFLOW",
            github().event::<Str>("workflow_run.name"),
        ))
        .add_env((
            "SOURCE_WORKFLOW_ID",
            github().event::<Str>("workflow_run.workflow_id"),
        ))
        .add_env((
            "SOURCE_CONCLUSION",
            github().event::<Str>("workflow_run.conclusion"),
        ))
        .add_env((
            "SOURCE_REF",
            github().event::<Str>("workflow_run.head_branch"),
        ))
        .add_env(("MACRO_WEBHOOK_URL", vars::MACRO_BUILD_ALERT_WEBHOOK_URL))
        .add_env(("MACRO_BOT_TOKEN", vars::MACRO_BUILD_ALERT_BOT_TOKEN))
}
