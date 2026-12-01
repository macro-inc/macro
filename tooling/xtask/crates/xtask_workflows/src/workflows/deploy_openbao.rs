//! `Deploy OpenBao` — previews or deploys one `infra/stacks/openbao` stack
//! (`macro-inc/openbao/<env>`), started by hand. Generated into
//! `deploy-openbao.yml`.
//!
//! No long-lived AWS key: each job exchanges its GitHub OIDC token for a
//! main-account role from `infra/stacks/openbao-ci`, and the stack's
//! `openbaoAccount` provider chains from there into the OpenBao account. The
//! preview job always runs, read-only; `up` waits for it, then for the
//! `openbao-<env>` GitHub environment's reviewers, and runs only from `main`.

use gh_workflow::expr::typed::{Expr, Str, github, input};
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

/// The read-only roles: `openbao-preview-main` here, which may only read and
/// assume `openbao-preview` in the OpenBao account.
fn preview_job() -> Job {
    let job = Job::default()
        .name(format!("Preview openbao/{}", environment()))
        .runs_on(runners::Runner::Mid.to_string())
        .timeout_minutes(30u32);
    pulumi_setup(
        job,
        format!("arn:aws:iam::{MAIN_ACCOUNT_ID}:role/openbao-ci/openbao-preview-main"),
    )
    .add_step(
        pulumi(
            "Preview",
            indoc::indoc! {r#"
            # The stack's `openbaoAccount` provider assumes this role instead
            # of the deploy role, so the preview stays read-only in both accounts.
            pulumi preview --stack "macro-inc/openbao/$OPENBAO_ENV" --diff --non-interactive \
              --config "openbao:deployRoleArn=$OPENBAO_PREVIEW_ROLE_ARN"
        "#},
        )
        .add_env((
            "OPENBAO_PREVIEW_ROLE_ARN",
            format!("arn:aws:iam::{OPENBAO_ACCOUNT_ID}:role/openbao-deploy/openbao-preview"),
        )),
    )
}

/// The write roles: `openbao-deploy-main-<env>`, whose OIDC trust names only
/// the `openbao-<env>` environment, so the environment's reviewers and branch
/// rule gate every token.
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
}

/// Checkout, the infra dependencies, Docker (the stack builds the OpenBao
/// image) and Pulumi, then OIDC credentials for `role`.
fn pulumi_setup(job: Job, role: String) -> Job {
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
    .add_step(credentials(role))
}

/// One hour, the most a chained session gets: the stack's provider assumes
/// the OpenBao-account role from this one.
fn credentials(role: String) -> Step<Use> {
    AwsActionsConfigureAwsCredentials::new("Assume the OpenBao role", REGION)
        .role_to_assume(role)
        .role_session_name(format!(
            "github-openbao-{}-{}",
            environment(),
            github().run_id()
        ))
        .role_duration_seconds(3600)
        .step()
}

fn pulumi(name: &str, script: &str) -> Step<Run> {
    Step::new(name)
        .run(format!("set -euo pipefail\n{script}"))
        .shell("bash")
        .working_directory(STACK_DIR)
        .add_env(("OPENBAO_ENV", environment()))
        // Only the Pulumi step sees the state token, not the actions before it.
        .add_env(("PULUMI_ACCESS_TOKEN", vars::PULUMI_ACCESS_TOKEN))
}
