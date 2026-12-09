//! `Sync Public Releases` — copies each release made here to the public
//! repository, where installed desktop apps and macrod still look for updates.
//!
//! Releases are made in this repository, and its release files can't be
//! downloaded without signing in. `scripts/sync_public_releases.ts` copies
//! every release published since [`vars::PUBLIC_RELEASES_SYNC_SINCE`] and the
//! `desktop-stable` channel: titles and files, never descriptions, each on a
//! tag at the head of the public default branch. It runs when a release is
//! published, when a workflow that attaches release files ends, and every few
//! minutes for whatever those miss.
//!
//! [`vars::PUBLIC_RELEASES_TOKEN`] writes the public repository's releases
//! and reads whether Actions is on there; the job's own token only reads this
//! repository's. A release made there starts that repository's own release
//! and deploy workflows, so the script copies nothing until Actions is off
//! there, and leaves a channel alone while the public feed is the later one.

use gh_workflow::expr::typed::github;
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Release, ReleaseType, Run, Schedule, Step,
    Workflow, WorkflowDispatch, WorkflowRun, WorkflowRunType,
};

use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// Where development happens and releases are made.
pub const SOURCE_REPOSITORY: &str = "macro-inc/macro-internal";

/// Where installed apps look for releases.
pub const TARGET_REPOSITORY: &str = "macro-inc/macro";

/// The workflows that attach files to a release after it is published. `Build
/// CEF with codecs` attaches too, but pull requests run it, and a pull request
/// must not start a job with a release's priority: the schedule copies its files.
const ATTACHING_WORKFLOWS: &[&str] = &[
    "Build Desktop on Tag",
    "Build Agent Daemon on Tag",
    "Android APK on Release",
];

/// Build the workflow.
pub fn sync_public_releases() -> Workflow {
    Workflow::new("Sync Public Releases")
        .on(Event::default()
            .release(Release::default().add_type(ReleaseType::Published))
            .workflow_run(
                WorkflowRun::default()
                    .workflows(
                        ATTACHING_WORKFLOWS
                            .iter()
                            .map(|name| (*name).to_owned())
                            .collect::<Vec<_>>(),
                    )
                    .add_type(WorkflowRunType::Completed),
            )
            .add_schedule(Schedule::new("*/10 * * * *"))
            .workflow_dispatch(WorkflowDispatch::default()))
        .permissions(Permissions::default().contents(Level::Read))
        .add_job("sync", sync_job())
}

fn sync_job() -> Job {
    Job::default()
        .name("Copy releases to the public repository")
        .runs_on(runners::Runner::Small.with_priority(runners::JobPriority::Production))
        // The public repository carries this file too, and must never run it.
        .cond(github().repository().eq(SOURCE_REPOSITORY))
        // Two runs copying at once would each replace the other's files.
        .concurrency(Concurrency::new("sync-public-releases").cancel_in_progress(false))
        .timeout_minutes(45u32)
        .add_step(sync())
}

fn sync() -> Step<Run> {
    Step::new("Copy new releases and the desktop update channel")
        .run(steps::node_script(include_str!(
            "scripts/sync_public_releases.ts"
        )))
        .shell("bash")
        .add_env(("SOURCE_TOKEN", github().token()))
        .add_env(("TARGET_TOKEN", vars::PUBLIC_RELEASES_TOKEN))
        .add_env(("TARGET_REPOSITORY", TARGET_REPOSITORY))
        .add_env(("SYNC_SINCE", vars::PUBLIC_RELEASES_SYNC_SINCE))
}
