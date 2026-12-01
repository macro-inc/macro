//! `Deploy OpenBao` — previews or deploys one `infra/stacks/openbao` stack
//! (`macro-inc/openbao/<env>`), started by hand. Generated into
//! `deploy-openbao.yml`.
//!
//! No long-lived AWS key, and no role hop between accounts: each job exchanges
//! its GitHub OIDC token twice, once for a main-account role from
//! `infra/stacks/openbao-ci` (the stack's main-account side), and once for a
//! role in the OpenBao account itself, which trusts only GitHub. They become
//! the `main` and `openbao` AWS profiles; the stack's `openbaoAccount` provider
//! reads `openbao`. The preview job always runs, read-only; `up` waits for it,
//! then for the `openbao-<env>` GitHub environment's reviewers, and runs only
//! from `main`, with the same stack config the preview showed.

use gh_workflow::expr::typed::{Expr, Str, always, github, input};
use gh_workflow::{
    Concurrency, Environment, Event, Job, Level, Permissions, Run, Step, Use, Workflow,
    WorkflowDispatch, WorkflowInput,
};

use crate::workflows::actions::{
    AwsActionsConfigureAwsCredentials, DockerSetupBuildxAction, PulumiActions,
};
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

const STACK_DIR: &str = "infra/stacks/openbao";
const MAIN_ACCOUNT_ID: &str = "569036502058";
const OPENBAO_ACCOUNT_ID: &str = "169344408001";
const REGION: &str = "us-east-1";

/// The `env` input: which stack. Only `dev` exists; add `prod` to the choice
/// in [`deploy_openbao`] once `infra/stacks/openbao` has a `Pulumi.prod.yaml`
/// and accepts the stack.
fn environment() -> Expr<Str> {
    input("env")
}

/// The `action` input: `preview`, or `up` after the preview.
fn action() -> Expr<Str> {
    input("action")
}

/// Build the workflow.
pub fn deploy_openbao() -> Workflow {
    Workflow::new("Deploy OpenBao")
        .on(Event::default().workflow_dispatch(
            WorkflowDispatch::default()
                .add_input(
                    "env",
                    // `prod` comes back once its stack exists; see `environment`.
                    WorkflowInput::choice(["dev"])
                        .description("The stack: macro-inc/openbao/<env>.")
                        .required(true)
                        .default("dev"),
                )
                .add_input(
                    "action",
                    WorkflowInput::choice(["preview", "up"])
                        .description(
                            "preview only, or preview then `pulumi up` once the openbao-<env> \
                             environment's reviewers approve. `up` runs only from main.",
                        )
                        .required(true)
                        .default("preview"),
                ),
        ))
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .add_job("preview", preview_job())
        .add_job("up", up_job())
}

/// The read-only roles: `openbao-preview` in the OpenBao account and
/// `openbao-preview-main` here, both trusting this workflow on any branch.
fn preview_job() -> Job {
    let job = Job::default()
        .name(format!("Preview openbao/{}", environment()))
        .runs_on(runners::Runner::Mid.to_string())
        .timeout_minutes(30u32);
    pulumi_setup(
        job,
        format!("arn:aws:iam::{OPENBAO_ACCOUNT_ID}:role/openbao-deploy/openbao-preview"),
        format!("arn:aws:iam::{MAIN_ACCOUNT_ID}:role/openbao-ci/openbao-preview-main"),
    )
    .add_step(pulumi(
        "Preview",
        indoc::indoc! {r#"
            pulumi preview --stack "macro-inc/openbao/$OPENBAO_ENV" --diff --non-interactive
        "#},
    ))
    .add_step(forget_credentials())
}

/// The write roles: `openbao-deploy-<env>` in the OpenBao account and
/// `openbao-deploy-main-<env>` here. Both trust only the `openbao-<env>`
/// environment on `main` through this workflow, so the environment's
/// reviewers and branch rule gate every token.
fn up_job() -> Job {
    let job = Job::default()
        .name(format!("Deploy openbao/{}", environment()))
        .needs(vec!["preview".to_string()])
        .cond(action().eq("up"))
        .environment(Environment {
            name: format!("openbao-{}", environment()),
            url: None,
        })
        // One deploy per stack at a time, and never cancel one mid-update.
        .concurrency(
            Concurrency::new(format!("deploy-openbao-{}", environment())).cancel_in_progress(false),
        )
        .runs_on(runners::Runner::Mid.to_string())
        .timeout_minutes(50u32)
        .add_step(
            Step::new("Refuse branches other than main")
                .run(indoc::indoc! {r#"
                    if [ "$GITHUB_REF" != refs/heads/main ]; then
                      echo "::error::Deploy OpenBao from main"
                      exit 1
                    fi
                "#})
                .shell("bash"),
        );
    pulumi_setup(
        job,
        format!(
            "arn:aws:iam::{OPENBAO_ACCOUNT_ID}:role/openbao-deploy/openbao-deploy-{}",
            environment()
        ),
        format!(
            "arn:aws:iam::{MAIN_ACCOUNT_ID}:role/openbao-ci/openbao-deploy-main-{}",
            environment()
        ),
    )
    .add_step(pulumi(
        "Deploy",
        indoc::indoc! {r#"
        pulumi up --yes --stack "macro-inc/openbao/$OPENBAO_ENV" --diff --non-interactive
    "#},
    ))
    .add_step(forget_credentials())
}

/// Checkout, the infra dependencies, Docker (the stack builds the OpenBao
/// image) and Pulumi, then one OIDC session per account, written as profiles.
fn pulumi_setup(job: Job, openbao_role: String, main_role: String) -> Job {
    // Only these jobs mint an OIDC token, so only they ask for one.
    job.permissions(Permissions {
        contents: Some(Level::Read),
        id_token: Some(Level::Write),
        ..Default::default()
    })
    .add_step(steps::checkout(false, false))
    .add_step(steps::setup_bun_pinned())
    .add_step(
        Step::new("Install infra dependencies")
            .run("bun install --frozen-lockfile")
            .shell("bash")
            .working_directory("infra"),
    )
    .add_step(DockerSetupBuildxAction::new("Set up Docker Buildx"))
    .add_step(PulumiActions::new("Install Pulumi"))
    .add_step(credentials(
        "Assume the OpenBao-account role",
        "openbao",
        openbao_role,
    ))
    .add_step(credentials(
        "Assume the main-account role",
        "main",
        main_role,
    ))
}

/// A session written only to the AWS profile `profile`, never to `AWS_*`
/// variables: with no environment credentials, each provider uses exactly
/// its profile. One hour, more than the `up` job's timeout.
fn credentials(name: &str, profile: &str, role: String) -> Step<Use> {
    AwsActionsConfigureAwsCredentials::new(name, REGION)
        .role_to_assume(role)
        .role_session_name(format!(
            "github-openbao-{}-{}",
            environment(),
            github().run_id()
        ))
        .role_duration_seconds(3600)
        .aws_profile(profile)
        .output_env_credentials(false)
        .step()
}

/// Runs even after a failure, so no session, nor a registry login the image
/// build left in the Docker config, outlives the job on the runner.
fn forget_credentials() -> Step<Run> {
    Step::new("Remove the AWS profiles")
        .run("rm -f ~/.aws/credentials ~/.aws/config ~/.docker/config.json")
        .shell("bash")
        .if_condition(always())
}

fn pulumi(name: &str, script: &str) -> Step<Run> {
    Step::new(name)
        .run(format!("set -euo pipefail\n{script}"))
        .shell("bash")
        .working_directory(STACK_DIR)
        .add_env(("OPENBAO_ENV", environment()))
        // The default provider's profile; `account.ts` names `openbao` itself.
        .add_env(("AWS_PROFILE", "main"))
        // Only the Pulumi step sees the state token, not the actions before it.
        .add_env(("PULUMI_ACCESS_TOKEN", vars::PULUMI_ACCESS_TOKEN))
}
