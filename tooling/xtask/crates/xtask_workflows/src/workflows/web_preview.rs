//! `Web Preview` — opt-in build and preview deploy of the web app for a PR.
//! Generated into `web_preview.yml`.
//!
//! Add the [`LABEL`] label to a PR and this builds the app as dev.macro.com is
//! built and deploys it to `<branch>-<nanoid>-preview.macro.com`; while the
//! label stays on, each push redeploys. The build used to run on every PR in
//! `Web App / Build`, but Typecheck already catches what fails a build, so a
//! bundle is built only for someone who will open it. `cleanup_preview`
//! removes the preview when the PR closes.
//!
//! Not a required status: a PR stays mergeable whatever its preview did, and
//! store releases skip it (`release_wait_for_checks.sh`). A failed deploy
//! fails the run. A run whose commit is no longer the PR's head, such as a
//! re-run of an older one, deploys nothing. A fork's PR has no credentials to
//! deploy with, so it gets no run.

use gh_workflow::expr::typed::{Bool, Expr, Json, Str, github};
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, PullRequest, PullRequestType, Run, Step, Workflow,
};

use crate::workflows::web_app_check_main::{checkout, mid_web_runner, with_pr_wasm_env};
use crate::workflows::{steps, vars};

mod preview;
#[cfg(test)]
mod test;

/// The label that asks for a preview.
pub const LABEL: &str = "web-preview";

/// The job's check name, which store releases leave out of their gate.
pub const JOB_NAME: &str = "Web Preview";

/// Build the workflow.
pub fn web_preview() -> Workflow {
    Workflow::new("Web Preview")
        .on(Event::default().pull_request(
            PullRequest::default()
                .add_type(PullRequestType::Labeled)
                .add_type(PullRequestType::Synchronize)
                .add_type(PullRequestType::Reopened),
        ))
        .permissions(Permissions::default().contents(Level::Read))
        .concurrency(
            // One group per PR for the runs that build, so a newer push
            // cancels the older build; a group per run for the rest, so adding
            // another label never cancels a build, nor does re-running an
            // older commit's run.
            Concurrency::new(format!(
                "web-preview-{}-{}",
                github().event::<Str>("pull_request.number"),
                wanted()
                    .and(github().run_attempt().eq("1"))
                    .then_else("build", github().run_id())
            ))
            .cancel_in_progress(true),
        )
        .add_job("build", build())
}

/// The label is on a PR from a branch of this repository, and this run was
/// not started by adding another label. `labeled` fires for every label and
/// `synchronize` for every push, so both read the PR's labels from the event.
fn wanted() -> Expr<Bool> {
    let labelled = github()
        .event::<Json>("pull_request.labels.*.name")
        .contains(LABEL);
    let other_label = github()
        .event::<Str>("action")
        .eq("labeled")
        .and(github().event::<Str>("label.name").ne(LABEL));
    let same_repo = github()
        .event::<Str>("pull_request.head.repo.full_name")
        .eq(github().repository());
    labelled.and(!other_label).and(same_repo)
}

/// The one web job without the Nix seed: it holds the preview deploy's AWS
/// credentials, and PR jobs write the seed.
fn build() -> Job {
    let (head, preview_credentials, preview_steps) = preview::steps();
    let job = Job::default()
        .name(JOB_NAME)
        .cond(wanted())
        .timeout_minutes(15u32)
        // Match deploy capacity for Vite's chunk-rendering memory peak.
        .runs_on(mid_web_runner())
        .permissions(
            Permissions::default()
                .contents(Level::Read)
                .pull_requests(Level::Write),
        )
        .add_step(checkout("Checkout Repo", false))
        .add_step(steps::mount_web_build_check_cache_volume(false))
        .add_step(steps::setup_nix())
        .add_step(steps::setup_reqs_web("Setup", false))
        .add_step(steps::configure_namespace_sccache(vars::WEB_SCCACHE_NAME))
        .add_step(steps::start_sccache_server())
        .add_step(run_build())
        .add_step(steps::show_sccache_stats())
        .add_step(head)
        .add_step(preview_credentials);
    preview_steps
        .into_iter()
        .fold(job, Job::add_step)
        .add_step(steps::teardown_nix())
}

fn run_build() -> Step<Run> {
    preview::build_env().into_iter().fold(
        with_pr_wasm_env(
            Step::new("Build")
                .run("just build-dev")
                .working_directory(xtask_paths::repo_dir!("apps/web")),
        ),
        Step::add_env,
    )
}
