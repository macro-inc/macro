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

use gh_workflow::expr::typed::{Expr, StepHandle, Str, always, github, input};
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

/// The OpenBao-account session, written as the `openbao` profile.
const OPENBAO_CREDENTIALS: StepHandle<()> = StepHandle::new("openbao-credentials", ());
/// The main-account session, written as the `main` profile.
const MAIN_CREDENTIALS: StepHandle<()> = StepHandle::new("main-credentials", ());

/// The `env` input: which stack, `dev` or `prod`.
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
                    WorkflowInput::choice(["dev", "prod"])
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
        &OPENBAO_CREDENTIALS,
        openbao_role,
    ))
    .add_step(credentials(
        "Assume the main-account role",
        &MAIN_CREDENTIALS,
        main_role,
    ))
    .add_step(write_profiles())
}

/// A session handed back as step outputs only, never as `AWS_*` variables:
/// with no environment credentials, each provider uses exactly its profile.
fn credentials(name: &str, handle: &StepHandle<()>, role: String) -> Step<Use> {
    AwsActionsConfigureAwsCredentials::new(name, REGION)
        .role_to_assume(role)
        .role_session_name(format!(
            "github-openbao-{}-{}",
            environment(),
            github().run_id()
        ))
        .role_duration_seconds(3600)
        .output_credentials(true)
        .output_env_credentials(false)
        .step()
        .id(handle.id())
}

fn write_profiles() -> Step<Run> {
    Step::new("Write the AWS profiles")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            umask 077
            mkdir -p ~/.aws
            cat > ~/.aws/credentials <<EOF
            [openbao]
            aws_access_key_id = $OPENBAO_ACCESS_KEY_ID
            aws_secret_access_key = $OPENBAO_SECRET_ACCESS_KEY
            aws_session_token = $OPENBAO_SESSION_TOKEN

            [main]
            aws_access_key_id = $MAIN_ACCESS_KEY_ID
            aws_secret_access_key = $MAIN_SECRET_ACCESS_KEY
            aws_session_token = $MAIN_SESSION_TOKEN
            EOF
        "#})
        .shell("bash")
        .add_env((
            "OPENBAO_ACCESS_KEY_ID",
            AwsActionsConfigureAwsCredentials::aws_access_key_id_output(OPENBAO_CREDENTIALS.id())
                .read(),
        ))
        .add_env((
            "OPENBAO_SECRET_ACCESS_KEY",
            AwsActionsConfigureAwsCredentials::aws_secret_access_key_output(
                OPENBAO_CREDENTIALS.id(),
            )
            .read(),
        ))
        .add_env((
            "OPENBAO_SESSION_TOKEN",
            AwsActionsConfigureAwsCredentials::aws_session_token_output(OPENBAO_CREDENTIALS.id())
                .read(),
        ))
        .add_env((
            "MAIN_ACCESS_KEY_ID",
            AwsActionsConfigureAwsCredentials::aws_access_key_id_output(MAIN_CREDENTIALS.id())
                .read(),
        ))
        .add_env((
            "MAIN_SECRET_ACCESS_KEY",
            AwsActionsConfigureAwsCredentials::aws_secret_access_key_output(MAIN_CREDENTIALS.id())
                .read(),
        ))
        .add_env((
            "MAIN_SESSION_TOKEN",
            AwsActionsConfigureAwsCredentials::aws_session_token_output(MAIN_CREDENTIALS.id())
                .read(),
        ))
}

/// Runs even after a failure, so no session outlives the job on the runner.
fn forget_credentials() -> Step<Run> {
    Step::new("Remove the AWS profiles")
        .run("rm -f ~/.aws/credentials")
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
