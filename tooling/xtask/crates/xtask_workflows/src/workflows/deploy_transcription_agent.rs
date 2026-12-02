//! `Deploy Transcription Agent` — deploys the call transcription agent
//! (`services/transcription`, the `macro-transcriber` LiveKit agent) to its
//! LiveKit Cloud project with `lk agent deploy`. LiveKit Cloud builds the
//! image from the service's Dockerfile and rolls it out. Generated into
//! `deploy_transcription_agent.yml`.
//!
//! Push to `main` (path-gated) deploys `dev`; prod deploys come through
//! `release-production`, which calls this workflow with `environment: prod`,
//! the split [`crate::workflows::deploy_ai_editing_worker`] uses. Manual
//! `workflow_dispatch` picks either env.
//!
//! The LiveKit project credentials come from the `cloud-storage-service`
//! Doppler config, read through its Secrets Manager sync with the AWS keys the
//! other deploys use, so the workflow needs no secret of its own.

use gh_workflow::expr::typed::{Expr, Str, input};
use gh_workflow::{
    Concurrency, Defaults, Event, Job, Level, Permissions, Push, Run, RunDefaults, Step, Use,
    Workflow, WorkflowCall, WorkflowCallSecret, WorkflowDispatch, WorkflowInput,
};

use crate::workflows::actions::AwsActionsConfigureAwsCredentials;
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// The LiveKit CLI release the deploy runs, and the SHA-256 of its
/// `lk_<version>_linux_amd64.tar.gz` (from the release's `checksums.txt`).
const LK_VERSION: &str = "2.19.4";
const LK_SHA256: &str = "cb0f769201faa13956a3999bee078ec63fd5f22b855a79c09d648283e50debae";

/// Dispatches and calls both pass one; `dev` is the fallback.
fn environment() -> Expr<Str> {
    input::<Str>("environment").or_else("dev")
}

/// Build the workflow.
pub fn deploy_transcription_agent() -> Workflow {
    Workflow::new("Deploy Transcription Agent")
        .on(Event::default()
            .push(
                Push::default()
                    .add_branch("main")
                    .add_path(xtask_paths::repo_glob!(
                        ".github/workflows/deploy_transcription_agent.yml"
                    ))
                    .add_path(xtask_paths::repo_glob!("services/transcription/**")),
            )
            .workflow_dispatch(
                WorkflowDispatch::default().add_input(
                    "environment",
                    WorkflowInput::choice(["dev", "prod"])
                        .description("The environment to deploy to")
                        .required(true)
                        .default("dev"),
                ),
            )
            .workflow_call(
                WorkflowCall::default()
                    .add_input(
                        "environment",
                        WorkflowInput::string()
                            .description("The environment to deploy to. e.g. (dev, prod)")
                            .required(true),
                    )
                    .add_secret(
                        "AWS_ACCESS_KEY",
                        WorkflowCallSecret::default().required(true),
                    )
                    .add_secret(
                        "AWS_SECRET_ACCESS_KEY",
                        WorkflowCallSecret::default().required(true),
                    ),
            ))
        .permissions(Permissions::default().contents(Level::Read))
        .concurrency(
            // Literal prefix rather than `github.workflow`: for workflow_call
            // runs that expression expands to the *caller's* name.
            Concurrency::new(format!("deploy-transcription-agent-{}", environment()))
                .cancel_in_progress(false),
        )
        .add_job("deploy", deploy())
}

fn deploy() -> Job {
    Job::default()
        .name("Deploy to LiveKit Cloud")
        .runs_on(runners::Runner::Small.with_environment_priority(environment()))
        .timeout_minutes(30u32)
        .defaults(
            Defaults::default().run(
                RunDefaults::default().working_directory(
                    xtask_paths::repo_dir!("services/transcription").to_string(),
                ),
            ),
        )
        .add_step(steps::checkout(false, false))
        .add_step(configure_aws())
        .add_step(install_lk())
        .add_step(deploy_step())
}

fn configure_aws() -> Step<Use> {
    AwsActionsConfigureAwsCredentials::new("Configure AWS Credentials", "us-east-1")
        .aws_access_key_id(vars::AWS_ACCESS_KEY)
        .aws_secret_access_key(vars::AWS_SECRET_ACCESS_KEY)
        .step()
}

fn install_lk() -> Step<Run> {
    Step::new("Install the LiveKit CLI").run(format!(
        indoc::indoc! {r#"
            set -euo pipefail
            archive="$RUNNER_TEMP/lk_{version}_linux_amd64.tar.gz"
            curl -fsSL --retry 6 --retry-all-errors --connect-timeout 20 --max-time 120 -o "$archive" "https://github.com/livekit/livekit-cli/releases/download/v{version}/lk_{version}_linux_amd64.tar.gz"
            echo "{sha256}  $archive" | sha256sum --check --quiet
            mkdir -p "$RUNNER_TEMP/lk"
            tar -xzf "$archive" -C "$RUNNER_TEMP/lk" lk
            echo "$RUNNER_TEMP/lk" >> "$GITHUB_PATH"
        "#},
        version = LK_VERSION,
        sha256 = LK_SHA256,
    ))
}

/// On push `inputs.environment` is empty, so this deploys `dev`.
fn deploy_step() -> Step<Run> {
    Step::new("Deploy with lk agent deploy")
        .run(include_str!("scripts/deploy_transcription_agent.sh"))
        .add_env(("DEPLOY_ENVIRONMENT", environment()))
        .add_env(("LK_NO_SKILLS_PROMPT", "1"))
}
