//! `source_items backfill and audit` — runs the `source_items` CLI
//! (`crates/source_items`) against the dev or prod MacroDB, by hand
//! (`workflow_dispatch`), for steps 3 and 4 of `docs/runbooks/source-items.md`.
//!
//! 1. `validate`: the inputs. The backfill runs only on the primary, and
//!    every run only from `main`: the runner can read both environments'
//!    database URLs.
//! 2. `build`: a static `source_items` binary from the workflow's commit, and
//!    its checksum, on Namespace: the migrator runner compiles nothing.
//! 3. `run`: on the in-VPC migrator runner, the only one that reaches the
//!    databases, verify the binary and run `status`, `backfill` or `audit` on
//!    the environment's primary or read replica.

use gh_workflow::expr::typed::{JobHandle, JobOutput, StepHandle, StepOutput, Str, github, input};
use gh_workflow::{
    Concurrency, Env, Event, Job, Level, Permissions, Run, Step, Workflow, WorkflowDispatch,
    WorkflowInput,
};

use crate::workflows::actions::{ActionsCheckout, ActionsDownloadArtifact};
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

const VALIDATE: JobHandle<()> = JobHandle::new("validate", ());

struct BuildOutputs {
    cli_sha256: JobOutput<Str>,
}
const BUILD: JobHandle<BuildOutputs> = JobHandle::new(
    "build",
    BuildOutputs {
        cli_sha256: JobOutput::new("build", "cli_sha256"),
    },
);

struct BuildCliOutputs {
    sha256: StepOutput<Str>,
}
const BUILD_CLI: StepHandle<BuildCliOutputs> = StepHandle::new(
    "build-cli",
    BuildCliOutputs {
        sha256: StepOutput::new("build-cli", "sha256"),
    },
);

const CLI_ARTIFACT: &str = "source-items-cli";
const CLI_PATH: xtask_paths::RuntimePath<'static> =
    xtask_paths::runtime_path!("target/source-items-cli");

/// Build the workflow.
pub fn source_items() -> Workflow {
    Workflow::new("source_items backfill and audit")
        .run_name(format!(
            "source_items {} on the {} {}",
            input::<Str>("command"),
            input::<Str>("environment"),
            input::<Str>("database")
        ))
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_dispatch(
            WorkflowDispatch::default()
                .add_input(
                    "environment",
                    WorkflowInput::choice(["dev", "prod"])
                        .description("Which MacroDB")
                        .required(true),
                )
                .add_input(
                    "command",
                    WorkflowInput::choice(["status", "backfill", "audit"])
                        .description(
                            "status reads the state; backfill fills the table; audit compares it with its inputs",
                        )
                        .required(true)
                        .default("status"),
                )
                .add_input(
                    "database",
                    WorkflowInput::choice(["primary", "replica"])
                        .description("The primary or its read replica; backfill runs only on the primary")
                        .required(true)
                        .default("primary"),
                ),
        ))
        // One run at a time, across environments: an audit beside a backfill
        // reports the backfill's progress, not drift, and a dev and a prod run
        // together would hold both migrator slots, so a deploy's migration
        // would wait for them. GitHub keeps one pending run per group: a
        // second dispatch while one waits cancels the waiting one.
        .concurrency(Concurrency::new("source-items").cancel_in_progress(false))
        .add_job(VALIDATE, validate())
        .add_job(BUILD, build())
        .add_job("run", run())
}

/// The inputs as the scripts read them.
fn with_inputs(step: Step<Run>) -> Step<Run> {
    step.add_env(Env::new("ENVIRONMENT", input::<Str>("environment")))
        .add_env(Env::new("COMMAND", input::<Str>("command")))
        .add_env(Env::new("DATABASE", input::<Str>("database")))
}

fn validate() -> Job {
    Job::default()
        .name("Validate the inputs")
        .runs_on(runners::Runner::Small.to_string())
        .timeout_minutes(10u32)
        .add_step(with_inputs(
            Step::new("Check the inputs")
                .run(include_str!("scripts/source_items_validate.sh"))
                .shell("bash"),
        ))
}

fn build() -> Job {
    Job::default()
        .name("Build the source_items CLI")
        .needs(vec![VALIDATE.to_string()])
        .runs_on(runners::Runner::Mid.with_cache_tag("firecracker-image"))
        .timeout_minutes(60u32)
        .add_output(
            BUILD.outputs.cli_sha256.name(),
            BUILD_CLI.outputs.sha256.read(),
        )
        .add_env(("CLI_DIR", CLI_PATH.as_str()))
        .add_step(
            ActionsCheckout::new("Checkout the workflow's commit")
                .r#ref(github().sha())
                .persist_credentials(false)
                .step(),
        )
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix_with_cache())
        .add_step(steps::setup_dev_shell_named("agent-daemon"))
        .add_step(steps::configure_namespace_sccache(vars::CI_SCCACHE_NAME))
        .add_step(
            Step::new("Build the source_items CLI")
                .run(include_str!("scripts/build_rollout_cli.sh"))
                .id(BUILD_CLI.id())
                .add_env(("CLI_PACKAGE", "source_items"))
                .add_env(("CLI_BIN", "source_items"))
                .add_env(("CLI_FEATURE", "cli"))
                .shell("bash"),
        )
        .add_step(steps::upload_artifact(CLI_ARTIFACT, CLI_PATH))
        .add_step(steps::teardown_nix())
}

fn run() -> Job {
    Job::default()
        .name(format!(
            "{} on the {} {}",
            input::<Str>("command"),
            input::<Str>("environment"),
            input::<Str>("database")
        ))
        .needs(vec![BUILD.to_string()])
        .runs_on(runners::DB_MIGRATOR)
        // The runbook expects 10–40 minutes for a production backfill.
        .timeout_minutes(180u32)
        .add_env(("CLI_DIR", CLI_PATH.as_str()))
        .add_step(
            ActionsDownloadArtifact::new("Download the source_items CLI")
                .name(CLI_ARTIFACT)
                .path(CLI_PATH.as_str())
                .step(),
        )
        .add_step(with_inputs(
            Step::new("Run source_items")
                .run(include_str!("scripts/source_items_run.sh"))
                .shell("bash")
                .add_env(("CLI_SHA256", BUILD.outputs.cli_sha256.read()))
                .add_env(("RUST_LOG", "info")),
        ))
}
