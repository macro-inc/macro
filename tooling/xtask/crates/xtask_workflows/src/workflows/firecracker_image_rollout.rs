//! `Firecracker image rollout` — builds a guest image and makes it the image
//! every teammate computer of an environment runs, through the environment's
//! teammates control plane (`teammates_admin images`). By hand
//! (`workflow_dispatch`, `dev` or `prod`) or on a schedule (the dev image
//! cadence: dev, the workflow's main commit, `macro-box/<UTC date>n`).
//!
//! 1. `validate`: what to roll out (the inputs, or the schedule's), then
//!    checks it. The image version is immutable
//!    (`<name>/<YYYY-MM-DD><letter>`, never a branch or `latest`), built from a
//!    full commit SHA on `main` at or after the agent trace wiring (#12046).
//! 2. `check-teammate`: `packages/teammate`'s typecheck and tests at the image
//!    commit. The image ships that package as every agent's runtime, and two
//!    changes green apart can break it together on `main`, so the image is
//!    never built from a commit they fail on. Runs on a reused version too,
//!    since it is only an install and the package's checks.
//! 3. `build`: build a static `teammates_admin` from the workflow's commit
//!    and record its checksum. Build `.#macro-box-firecracker` at the image
//!    commit and publish the compressed files and digests to the cache bucket.
//!    Reuse the manifest for an already published version from that commit.
//! 4. `roll out`: with only the environment's `TEAMMATES_OPERATOR_KEY`, read
//!    from agent-harness-service's Doppler config (`dev` or `prd`; no
//!    database or AWS access; prod only from `main` by a repository admin or
//!    maintainer, checked in `validate`): `images publish`,
//!    `images wait-staged` until every admitting host has staged it, then
//!    `images set-desired` for the agent and regular families. The control
//!    plane converges every computer; no computer list or batch size.

use gh_workflow::expr::typed::{
    JobHandle, JobOutput, StepHandle, StepOutput, Str, always, github, input,
};
use gh_workflow::{
    Concurrency, Env, Event, Job, Level, Permissions, Run, Schedule, Step, Workflow,
    WorkflowDispatch, WorkflowInput,
};

use crate::workflows::actions::{ActionsCheckout, ActionsDownloadArtifact};
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// What the run rolls out, resolved from the inputs or the schedule.
struct ValidateOutputs {
    environment: JobOutput<Str>,
    image_version: JobOutput<Str>,
    source_sha: JobOutput<Str>,
}
const VALIDATE: JobHandle<ValidateOutputs> = JobHandle::new(
    "validate",
    ValidateOutputs {
        environment: JobOutput::new("validate", "environment"),
        image_version: JobOutput::new("validate", "image_version"),
        source_sha: JobOutput::new("validate", "source_sha"),
    },
);

struct ResolveOutputs {
    environment: StepOutput<Str>,
    image_version: StepOutput<Str>,
    source_sha: StepOutput<Str>,
}
const RESOLVE: StepHandle<ResolveOutputs> = StepHandle::new(
    "resolve",
    ResolveOutputs {
        environment: StepOutput::new("resolve", "environment"),
        image_version: StepOutput::new("resolve", "image_version"),
        source_sha: StepOutput::new("resolve", "source_sha"),
    },
);

/// The dev image cadence: weekdays at 06:30 UTC, when little else is building.
const DEV_CADENCE: &str = "30 6 * * 1-5";

/// How long the hosts may take to stage an image: a download and the goldens.
const STAGE_TIMEOUT_MINUTES: u32 = 180;
const CHECK_TEAMMATE: JobHandle<()> = JobHandle::new("check-teammate", ());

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

/// The artifact `build` hands `roll out`: the source commit and file digests.
const FILES_ARTIFACT: &str = "firecracker-image-files";
const FILES_PATH: xtask_paths::RuntimePath<'static> =
    xtask_paths::runtime_path!("target/firecracker-image");
const CLI_ARTIFACT: &str = "firecracker-image-cli";
const CLI_PATH: xtask_paths::RuntimePath<'static> =
    xtask_paths::runtime_path!("target/firecracker-image-cli");

/// Build the workflow.
pub fn firecracker_image_rollout() -> Workflow {
    Workflow::new("Firecracker image rollout")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .add_schedule(Schedule::new(DEV_CADENCE))
            .workflow_dispatch(
                WorkflowDispatch::default()
                    .add_input(
                        "environment",
                        WorkflowInput::choice(["dev", "prod"])
                            .description("Where the image rolls out")
                            .required(true),
                    )
                    .add_input(
                        "image_version",
                        WorkflowInput::string()
                            .description("Immutable image version, e.g. macro-box/2026-11-24a")
                            .required(true),
                    )
                    .add_input(
                        "source_sha",
                        WorkflowInput::string()
                            .description("Full commit SHA on main the image is built from")
                            .required(true),
                    ),
            ))
        .concurrency(
            // A scheduled run has no inputs: it is dev's.
            Concurrency::new(format!(
                "firecracker-image-rollout-{}",
                input::<Str>("environment").or_else("dev")
            ))
            .cancel_in_progress(false),
        )
        .add_job(VALIDATE, validate())
        .add_job(CHECK_TEAMMATE, check_teammate())
        .add_job(BUILD, build())
        .add_job("roll-out", roll_out())
}

/// What the run rolls out, as the scripts read it, from `validate`.
fn with_rollout(step: Step<Run>) -> Step<Run> {
    step.add_env(Env::new("ENVIRONMENT", VALIDATE.outputs.environment.read()))
        .add_env(Env::new(
            "IMAGE_VERSION",
            VALIDATE.outputs.image_version.read(),
        ))
        .add_env(Env::new("SOURCE_SHA", VALIDATE.outputs.source_sha.read()))
}

/// The bucket and its credentials, for the steps that touch the image files.
fn with_bucket(step: Step<Run>) -> Step<Run> {
    step.add_env(Env::new("NIX_CACHE_URL", vars::NIX_CACHE_URL))
        .add_env(Env::new("AWS_ACCESS_KEY_ID", vars::AWS_ACCESS_KEY))
        .add_env(Env::new(
            "AWS_SECRET_ACCESS_KEY",
            vars::AWS_SECRET_ACCESS_KEY,
        ))
}

fn validate() -> Job {
    Job::default()
        .name("Validate the inputs")
        .runs_on(runners::Runner::Small.to_string())
        .timeout_minutes(10u32)
        // One commit: the script fetches main's commits itself. A full checkout
        // fetches every branch's history and can outlast the job's timeout.
        .add_output(
            VALIDATE.outputs.environment.name(),
            RESOLVE.outputs.environment.read(),
        )
        .add_output(
            VALIDATE.outputs.image_version.name(),
            RESOLVE.outputs.image_version.read(),
        )
        .add_output(
            VALIDATE.outputs.source_sha.name(),
            RESOLVE.outputs.source_sha.read(),
        )
        .add_step(steps::checkout(false, false))
        .add_step(
            Step::new("Resolve what to roll out")
                .run(include_str!("scripts/firecracker_image_rollout_resolve.sh"))
                .id(RESOLVE.id())
                .shell("bash")
                .add_env(Env::new("EVENT_NAME", github().event_name()))
                .add_env(Env::new("INPUT_ENVIRONMENT", input::<Str>("environment")))
                .add_env(Env::new(
                    "INPUT_IMAGE_VERSION",
                    input::<Str>("image_version"),
                ))
                .add_env(Env::new("INPUT_SOURCE_SHA", input::<Str>("source_sha"))),
        )
        .add_step(
            Step::new("Check what to roll out")
                .run(include_str!(
                    "scripts/firecracker_image_rollout_validate.sh"
                ))
                .shell("bash")
                .add_env(Env::new("ENVIRONMENT", RESOLVE.outputs.environment.read()))
                .add_env(Env::new(
                    "IMAGE_VERSION",
                    RESOLVE.outputs.image_version.read(),
                ))
                .add_env(Env::new("SOURCE_SHA", RESOLVE.outputs.source_sha.read()))
                // To fetch main's history, and to read the dispatcher's role for a prod rollout.
                .add_env(Env::new("GH_TOKEN", github().token())),
        )
}

/// The toolchain comes from the workflow's commit, as in [`build`]; the
/// package, its dependencies and the SDK it imports from the image's commit.
/// Mounts only the Nix store and Bun's package cache from the web volume,
/// never the `node_modules` pull requests leave there.
fn check_teammate() -> Job {
    Job::default()
        .name("Check the teammate package")
        .needs(vec![VALIDATE.to_string()])
        .runs_on(runners::Runner::Mid.with_cache_tag(vars::WEB_CI_CACHE_TAG))
        .timeout_minutes(20u32)
        .add_step(
            ActionsCheckout::new("Checkout the workflow's commit")
                .r#ref(github().sha())
                .persist_credentials(false)
                .step(),
        )
        .add_step(steps::mount_web_cache_volume(false))
        .add_step(steps::setup_nix())
        .add_step(steps::setup_dev_shell())
        .add_step(
            ActionsCheckout::new("Checkout the image's commit")
                .r#ref(VALIDATE.outputs.source_sha.read())
                .persist_credentials(false)
                .clean(false)
                .step(),
        )
        .add_step(Step::new("Install dependencies").run("bun install --frozen-lockfile"))
        // The teammate imports the SDK by its package exports, which point at
        // `dist/`.
        .add_step(
            Step::new("Build the SDK")
                .run("bun run build")
                .working_directory(xtask_paths::repo_dir!("packages/sdk")),
        )
        .add_step(
            Step::new("Typecheck and test the teammate package")
                .run("bun run check")
                .working_directory(xtask_paths::repo_dir!("packages/teammate")),
        )
        .add_step(steps::teardown_nix())
}

fn build() -> Job {
    Job::default()
        .name("Build and publish the image")
        .needs(vec![VALIDATE.to_string(), CHECK_TEAMMATE.to_string()])
        .runs_on(runners::Runner::Mid.with_cache_tag("firecracker-image"))
        // A cold /nix volume builds the guest's closure from source (herdr and
        // its Zig dependencies among it): over two hours.
        .timeout_minutes(300u32)
        .add_output(
            BUILD.outputs.cli_sha256.name(),
            BUILD_CLI.outputs.sha256.read(),
        )
        .add_env(("FILES_DIR", FILES_PATH.as_str()))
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
            Step::new("Build the rollout CLI")
                .run(include_str!("scripts/build_rollout_cli.sh"))
                .id(BUILD_CLI.id())
                .add_env(("CLI_PACKAGE", "teammates_admin"))
                .add_env(("CLI_BIN", "teammates_admin"))
                // Without `mail`, which links Kafka's C library; `operator`
                // is what gives it `--env` and `images`.
                .add_env(("CLI_DEFAULT_FEATURES", "false"))
                .add_env(("CLI_FEATURE", "operator"))
                .shell("bash"),
        )
        .add_step(steps::upload_artifact(CLI_ARTIFACT, CLI_PATH))
        .add_step(
            ActionsCheckout::new("Checkout the image's commit")
                .r#ref(VALIDATE.outputs.source_sha.read())
                .persist_credentials(false)
                .clean(false)
                .step(),
        )
        .add_step(
            Step::new("Record the store before the build")
                .run(include_str!("scripts/firecracker_image_store_snapshot.sh"))
                .shell("bash"),
        )
        .add_step(with_bucket(with_rollout(
            Step::new("Build, hash and publish the image")
                .run(include_str!("scripts/firecracker_image_rollout_build.sh"))
                .shell("bash"),
        )))
        .add_step(steps::upload_artifact(FILES_ARTIFACT, FILES_PATH))
        // After a failed or cancelled build too: the next one starts from
        // what this one finished.
        .add_step(
            Step::new("Push what the build built to the nix cache")
                .run(include_str!("scripts/firecracker_image_cache_push.sh"))
                .shell("bash")
                .if_condition(always())
                .add_env(Env::new("NIX_CACHE_URL", vars::NIX_CACHE_URL))
                .add_env(Env::new(
                    "NIX_CACHE_SIGNING_KEY",
                    vars::NIX_CACHE_SIGNING_KEY,
                ))
                .add_env(Env::new("AWS_ACCESS_KEY_ID", vars::AWS_ACCESS_KEY))
                .add_env(Env::new(
                    "AWS_SECRET_ACCESS_KEY",
                    vars::AWS_SECRET_ACCESS_KEY,
                )),
        )
        .add_step(steps::teardown_nix())
}

fn roll_out() -> Job {
    Job::default()
        .name(format!(
            "Roll out ({})",
            VALIDATE.outputs.environment.read()
        ))
        .needs(vec![VALIDATE.to_string(), BUILD.to_string()])
        .runs_on(runners::Runner::Small.to_string())
        .timeout_minutes(STAGE_TIMEOUT_MINUTES + 30)
        .add_env(("FILES_DIR", FILES_PATH.as_str()))
        .add_env(("CLI_DIR", CLI_PATH.as_str()))
        .add_step(steps::download_artifacts(FILES_PATH, Some(FILES_ARTIFACT)))
        .add_step(
            ActionsDownloadArtifact::new("Download Rollout CLI")
                .name(CLI_ARTIFACT)
                .path(CLI_PATH.as_str())
                .step(),
        )
        .add_step(with_rollout(
            Step::new("Publish the image, wait until it is staged, set it desired")
                .run(include_str!("scripts/firecracker_image_rollout_run.sh"))
                .shell("bash")
                .add_env(("CLI_SHA256", BUILD.outputs.cli_sha256.read()))
                .add_env(("STAGE_TIMEOUT_MINUTES", STAGE_TIMEOUT_MINUTES.to_string()))
                .add_env(Env::new("DOPPLER_TOKEN", vars::DOPPLER_TOKEN))
                .add_env(Env::new(
                    "RUN_URL",
                    format!(
                        "{}/{}/actions/runs/{}",
                        github().server_url(),
                        github().repository(),
                        github().run_id()
                    ),
                )),
        ))
}
