//! `Deploy Monitoring` — previews `infra/stacks/monitoring` (`macro-inc/prod`)
//! on pull requests and applies it on pushes to `main` touching the stack.
//! Generated into `deploy-monitoring.yml`.
//!
//! `infra/stacks/monitoring` manages org-global Datadog monitors, synthetics
//! and dashboards only (no AWS resources, Docker builds, or Nix builds).
//! Markdown-only edits under `infra/stacks/monitoring/` do not trigger runs.
//! Production deploys serialize on a single concurrency group with
//! `cancel-in-progress: false` so an in-flight `pulumi up` is never interrupted.

use gh_workflow::expr::typed::{Bool, Expr, Str, github, input};
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, PullRequest, Push, Step, Use, Workflow,
    WorkflowDispatch, WorkflowInput,
};

use crate::workflows::actions::PulumiActions;
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

const STACK_DIR: &str = "infra/stacks/monitoring";
const STACK_NAME: &str = "macro-inc/prod";
const DD_HOST: &str = "https://api.us5.datadoghq.com/";
#[cfg(test)]
const STACK_GLOB: &str = "infra/stacks/monitoring/**";
const MARKDOWN_IGNORE_GLOB: &str = "!infra/stacks/monitoring/**/*.md";

/// A pull request from a branch of this repository (never an untrusted fork).
fn same_repo_pr() -> Expr<Bool> {
    github().event_name().eq("pull_request").and(
        github()
            .event::<Str>("pull_request.head.repo.full_name")
            .eq(github().repository()),
    )
}

/// Build the workflow.
pub fn deploy_monitoring() -> Workflow {
    Workflow::new("Deploy Monitoring")
        .on(Event::default()
            .pull_request(
                PullRequest::default()
                    .add_branch("main")
                    .add_path(xtask_paths::repo_glob!("infra/stacks/monitoring/**"))
                    .add_path(MARKDOWN_IGNORE_GLOB),
            )
            .push(
                Push::default()
                    .add_branch("main")
                    .add_path(xtask_paths::repo_glob!("infra/stacks/monitoring/**"))
                    .add_path(MARKDOWN_IGNORE_GLOB),
            )
            .workflow_dispatch(
                WorkflowDispatch::default().add_input(
                    "action",
                    WorkflowInput::choice(["preview", "up"])
                        .description(
                            "Run `pulumi preview` (default) or `pulumi up` on macro-inc/prod \
                             (`up` runs only from main).",
                        )
                        .required(true)
                        .default("preview"),
                ),
            ))
        .permissions(Permissions::default().contents(Level::Read))
        .add_job("preview", preview_job())
        .add_job("deploy", deploy_job())
}

/// Dry-run preview on pull requests touching `infra/stacks/monitoring/**` or on
/// manual `workflow_dispatch` with `action: preview`.
fn preview_job() -> Job {
    let is_pr = github().event_name().eq("pull_request");
    let dispatch_preview = github()
        .event_name()
        .eq("workflow_dispatch")
        .and(input::<Str>("action").eq("preview"));
    let preview_group = is_pr
        .clone()
        .then_else(github().head_ref(), github().run_id());

    setup_steps(
        Job::default()
            .name("Preview monitoring/prod")
            .cond(same_repo_pr().or(dispatch_preview))
            .permissions(
                Permissions::default()
                    .contents(Level::Read)
                    .pull_requests(Level::Write),
            )
            .concurrency(
                Concurrency::new(format!("deploy-monitoring-preview-{preview_group}"))
                    .cancel_in_progress(true),
            )
            .runs_on(runners::Runner::Small.to_string())
            .timeout_minutes(20u32),
    )
    .add_step(preview_step(is_pr))
}

/// Serialized production deploy on pushes to `main` touching
/// `infra/stacks/monitoring/**` or on manual `workflow_dispatch` with
/// `action: up` from `main`.
fn deploy_job() -> Job {
    let push_main = github()
        .event_name()
        .eq("push")
        .and(github().git_ref().eq("refs/heads/main"));
    let dispatch_up = github()
        .event_name()
        .eq("workflow_dispatch")
        .and(input::<Str>("action").eq("up"));

    let job = Job::default()
        .name("Deploy monitoring/prod")
        .cond(push_main.or(dispatch_up))
        // One deploy at a time, and never cancel an in-flight `pulumi up`.
        .concurrency(Concurrency::new("deploy-monitoring-prod").cancel_in_progress(false))
        .runs_on(runners::Runner::Small.to_string())
        .timeout_minutes(30u32)
        .add_step(
            Step::new("Refuse branches other than main")
                .run(indoc::indoc! {r#"
                    if [ "$GITHUB_REF" != refs/heads/main ]; then
                      echo "::error::Deploy monitoring from main"
                      exit 1
                    fi
                "#})
                .shell("bash"),
        );

    setup_steps(job)
        .add_step(PulumiActions::new("Install Pulumi"))
        .add_step(deploy_step())
}

fn setup_steps(job: Job) -> Job {
    job.add_step(steps::checkout(false, false))
        .add_step(steps::setup_bun_pinned())
        .add_step(
            Step::new("Install infra dependencies")
                .run("bun install --frozen-lockfile")
                .shell("bash")
                .working_directory("infra"),
        )
}

fn preview_step(comment_on_pr: Expr<Bool>) -> Step<Use> {
    pulumi_env(
        PulumiActions::new("Preview monitoring/prod")
            .command("preview")
            .stack_name(STACK_NAME)
            .work_dir(STACK_DIR)
            .diff(true)
            .comment_on_pr(comment_on_pr)
            .comment_on_summary(true)
            .github_token(github().token())
            .step(),
    )
}

fn deploy_step() -> Step<gh_workflow::Run> {
    pulumi_env(
        Step::new("Deploy monitoring/prod")
            .run(format!(
                "set -euo pipefail\npulumi up --yes --stack {STACK_NAME} --diff --non-interactive\n"
            ))
            .shell("bash")
            .working_directory(STACK_DIR),
    )
}

/// Only the Pulumi step receives Pulumi and Datadog secrets; `GITHUB_TOKEN`
/// authenticates provider plugin downloads from GitHub Releases.
fn pulumi_env<T>(step: Step<T>) -> Step<T> {
    step.add_env(("PULUMI_ACCESS_TOKEN", vars::PULUMI_ACCESS_TOKEN))
        .add_env(("DD_API_KEY", vars::DD_API_KEY))
        .add_env(("DD_APP_KEY", vars::DD_APP_KEY))
        .add_env(("DD_HOST", DD_HOST))
        .add_env(("GITHUB_TOKEN", github().token()))
}
