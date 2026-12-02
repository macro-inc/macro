//! `Teammate broadcast` — sends the emergency broadcasts merged into
//! `teammates/broadcasts/` (its README has the format) to the agent harness,
//! dev first, then prod.
//!
//! On a push to `main` that touches the folder, `plan` takes the files the
//! push added between `github.event.before` and the pushed commit; a
//! modified, deleted or renamed one fails the run, since the files are
//! append-only. It validates each, builds its request body and hands the
//! bodies to the send jobs as an artifact, so the text never lands in a
//! log. A dispatch from `main` is the break-glass: it sends one existing file
//! to one environment. `send-dev`, then `send-prod` (only once dev
//! succeeded or had nothing to send) post them in filename order with the
//! GitHub environment's `TEAMMATE_BROADCAST_INTERNAL_KEY`; the harness
//! answers a resend of the same content 200, so re-running a run is safe.
//! Everything runs on GitHub's hosted runner, so a broadcast goes out when
//! Namespace has no runners to give. The same rules run on pull requests in
//! [`super::check_teammate_broadcasts`] (`scripts/teammate_broadcast.ts`).

use gh_workflow::expr::typed::{
    Flag, JobHandle, JobOutput, StepHandle, StepOutput, Str, cancelled, github, input,
};
use gh_workflow::{
    Concurrency, Environment, Event, Job, Level, Permissions, Push, Step, Workflow,
    WorkflowDispatch, WorkflowInput,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::{ActionsCheckout, ActionsDownloadArtifact};
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

pub const FILE: &str = "teammate-broadcast.yml";

const PATHS: &[RepoGlob<'static>] = &[xtask_paths::repo_glob!("teammates/broadcasts/**")];

/// The agent harness behind each environment's gateway: the `dev` and `prod`
/// of `AgentHarnessServiceUrl` in `crates/macro_service_urls`, copied because
/// that crate pulls in `workspace-hack` and with it most of the workspace's
/// dependencies; a test fails when they drift.
const DEV_URL: &str = "https://dev-gateway.macro.com/agent-harness";
const PROD_URL: &str = "https://gateway.macro.com/agent-harness";

const ARTIFACT: &str = "teammate-broadcasts";
const ARTIFACT_DIR: xtask_paths::RuntimePath<'static> =
    xtask_paths::runtime_path!("target/teammate-broadcast");
const BROADCASTS_FILE: &str = "target/teammate-broadcast/broadcasts.json";

struct PlanOutputs {
    dev: JobOutput<Flag>,
    prod: JobOutput<Flag>,
}
const PLAN: JobHandle<PlanOutputs> = JobHandle::new(
    "plan",
    PlanOutputs {
        dev: JobOutput::new("plan", "dev"),
        prod: JobOutput::new("plan", "prod"),
    },
);

struct PlanStepOutputs {
    dev: StepOutput<Flag>,
    prod: StepOutput<Flag>,
}
const PLAN_STEP: StepHandle<PlanStepOutputs> = StepHandle::new(
    "plan",
    PlanStepOutputs {
        dev: StepOutput::new("plan", "dev"),
        prod: StepOutput::new("plan", "prod"),
    },
);

const SEND_DEV: JobHandle<()> = JobHandle::new("send-dev", ());

/// Build the workflow.
pub fn teammate_broadcast() -> Workflow {
    let push = PATHS
        .iter()
        .fold(Push::default().add_branch("main"), |push, path| {
            push.add_path(*path)
        });
    Workflow::new("Teammate broadcast")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().push(push).workflow_dispatch(
            WorkflowDispatch::default()
                .add_input(
                    "id",
                    WorkflowInput::string()
                        .description("Break-glass: the broadcast to send, its file name in teammates/broadcasts without .md")
                        .required(true),
                )
                .add_input(
                    "environment",
                    WorkflowInput::choice(["dev", "prod"])
                        .description("The one environment to send it to")
                        .required(true),
                ),
        ))
        // One run at a time and never cancelled, so two runs' sends never
        // interleave. GitHub keeps only the newest waiting run in a group:
        // a third run queued behind a waiting one cancels it, and that
        // push's broadcasts need the break-glass dispatch.
        .concurrency(Concurrency::new("teammate-broadcast").cancel_in_progress(false))
        .add_job(PLAN, plan())
        .add_job(SEND_DEV, send_dev())
        .add_job("send-prod", send_prod())
}

fn plan() -> Job {
    Job::default()
        .name("Validate the new broadcasts")
        .runs_on(runners::GITHUB_LINUX)
        .timeout_minutes(10u32)
        // The pull request that merged the commit, for the broadcast's source.
        .permissions(Permissions {
            contents: Some(Level::Read),
            pull_requests: Some(Level::Read),
            ..Default::default()
        })
        .add_output(PLAN.outputs.dev.name(), PLAN_STEP.outputs.dev.read())
        .add_output(PLAN.outputs.prod.name(), PLAN_STEP.outputs.prod.read())
        .add_step(
            ActionsCheckout::new("Checkout the broadcasts")
                .r#ref(github().sha())
                .persist_credentials(false)
                .sparse_checkout("teammates/broadcasts")
                .step(),
        )
        .add_step(
            Step::new("Validate and build the requests")
                .run(steps::node_script_calling(
                    include_str!("scripts/teammate_broadcast.ts"),
                    "plan",
                ))
                .id(PLAN_STEP.id())
                .shell("bash")
                .add_env(("GH_TOKEN", github().token()))
                .add_env(("REPOSITORY", github().repository()))
                .add_env(("EVENT_NAME", github().event_name()))
                .add_env(("REF", github().git_ref()))
                .add_env(("SHA", github().sha()))
                .add_env(("ACTOR", github().actor()))
                .add_env(("BEFORE", github().event::<Str>("before")))
                .add_env(("INPUT_ID", input::<Str>("id")))
                .add_env(("INPUT_ENVIRONMENT", input::<Str>("environment")))
                .add_env(("BROADCASTS_FILE", BROADCASTS_FILE)),
        )
        .add_step(
            steps::upload_artifact_action(ARTIFACT, ARTIFACT_DIR)
                .retention_days(7)
                .step(),
        )
}

/// Post the planned broadcasts for `environment` from its GitHub environment.
fn send(environment: &str, url: &str) -> Job {
    Job::default()
        .name(format!("Send to {environment}"))
        .runs_on(runners::GITHUB_LINUX)
        .timeout_minutes(10u32)
        .environment(Environment {
            name: format!("teammate-broadcast-{environment}"),
            url: None,
        })
        .add_step(
            ActionsDownloadArtifact::new("Download the requests")
                .name(ARTIFACT)
                .path(ARTIFACT_DIR.as_str())
                .step(),
        )
        .add_step(
            Step::new(format!("Send the broadcasts to {environment}"))
                .run(steps::node_script_calling(
                    include_str!("scripts/teammate_broadcast.ts"),
                    "send",
                ))
                .shell("bash")
                .add_env(("ENVIRONMENT", environment))
                .add_env(("URL", url))
                .add_env(("BROADCASTS_FILE", BROADCASTS_FILE))
                .add_env((
                    "TEAMMATE_BROADCAST_INTERNAL_KEY",
                    vars::TEAMMATE_BROADCAST_INTERNAL_KEY,
                )),
        )
}

fn send_dev() -> Job {
    send("dev", DEV_URL)
        .needs(vec![PLAN.to_string()])
        .cond(PLAN.outputs.dev.read().is_set())
}

/// After dev, or without it when nothing goes to dev (a prod-only file or a
/// dispatch to prod); never after a failed or cancelled dev send.
fn send_prod() -> Job {
    let dev_done = SEND_DEV
        .result()
        .eq("success")
        .or(SEND_DEV.result().eq("skipped"));
    send("prod", PROD_URL)
        .needs(vec![PLAN.to_string(), SEND_DEV.to_string()])
        .cond(
            (!cancelled())
                .and(PLAN.result().eq("success"))
                .and(dev_done)
                .and(PLAN.outputs.prod.read().is_set()),
        )
}
