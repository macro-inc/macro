//! `Deploy All Services` — the shared cloud-storage deploy pipeline: warm the
//! two shared dep closures onto sticky disks, fan a build matrix out per
//! service (binaries via crane, lambdas via crane + cargo-zigbuild), hand the
//! artifacts off through Namespace artifact storage, apply the platform
//! stacks every service reads from (Doppler projects, internal RPC
//! certificates), run DB migrations, then deploy every service via Pulumi:
//! first the services others deploy after (`deploy_after` in
//! `.github/services-config.json`), then the rest. Called by `deploy_on_push`
//! (dev) and `release-production` (prod), and manually dispatchable.
//! Generated into `deploy_all_services.yml` (replaces the hand-written
//! `deploy-all-services.yml`).

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, Json, StepHandle, StepOutput, Str, all_needs_results,
    always, cancelled, format, from_json, github, input, matrix, runner, to_json, whole_needs,
};
use gh_workflow::{
    Concurrency, Env, Event, Job, Level, Permissions, Run, Step, Strategy, Use, Workflow,
    WorkflowCall, WorkflowCallSecret, WorkflowDispatch, WorkflowInput,
};

use crate::workflows::actions::{
    AwsActionsConfigureAwsCredentials, LocalDeployCloudStoragePulumi, LocalGetProjectName,
    LocalMigrateCloudStorageDb, PulumiActions,
};
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

pub(crate) struct SetupOutputs {
    /// Every enabled service, as a JSON array.
    pub services: JobOutput<Str>,
    /// The enabled services another one deploys after, as a JSON array.
    pub early_services: JobOutput<Str>,
    /// The other enabled services, as a JSON array.
    pub later_services: JobOutput<Str>,
    /// The enabled services that build binaries, as a JSON array.
    pub binary_services: JobOutput<Str>,
    /// The enabled services that build lambdas, as a JSON array.
    pub lambda_services: JobOutput<Str>,
}

/// The job that lists which services to build and deploy.
pub(crate) const SETUP: JobHandle<SetupOutputs> = JobHandle::new(
    "setup",
    SetupOutputs {
        services: JobOutput::new("setup", "matrix"),
        early_services: JobOutput::new("setup", "early"),
        later_services: JobOutput::new("setup", "later"),
        binary_services: JobOutput::new("setup", "binaries"),
        lambda_services: JobOutput::new("setup", "lambdas"),
    },
);

pub(crate) struct SetMatrixOutputs {
    /// Every enabled service, as a JSON array.
    pub services: StepOutput<Str>,
    /// The enabled services another one deploys after, as a JSON array.
    pub early_services: StepOutput<Str>,
    /// The other enabled services, as a JSON array.
    pub later_services: StepOutput<Str>,
    /// The enabled services that build binaries, as a JSON array.
    pub binary_services: StepOutput<Str>,
    /// The enabled services that build lambdas, as a JSON array.
    pub lambda_services: StepOutput<Str>,
}

/// The step that writes [`SETUP`]'s outputs.
pub(crate) const SET_MATRIX: StepHandle<SetMatrixOutputs> = StepHandle::new(
    "set-matrix",
    SetMatrixOutputs {
        services: StepOutput::new("set-matrix", "matrix"),
        early_services: StepOutput::new("set-matrix", "early"),
        later_services: StepOutput::new("set-matrix", "later"),
        binary_services: StepOutput::new("set-matrix", "binaries"),
        lambda_services: StepOutput::new("set-matrix", "lambdas"),
    },
);

pub(crate) const WARM_BINARIES: JobHandle<()> = JobHandle::new("warm-binaries", ());
pub(crate) const WARM_LAMBDAS: JobHandle<()> = JobHandle::new("warm-lambdas", ());
pub(crate) const BUILD_SERVICE_BINARIES: JobHandle<()> =
    JobHandle::new("build-service-binaries", ());
pub(crate) const BUILD_LAMBDA_ARTIFACTS: JobHandle<()> =
    JobHandle::new("build-lambda-artifacts", ());
pub(crate) const MIGRATE_DB: JobHandle<()> = JobHandle::new("migrate-db", ());
pub(crate) const MIGRATION_RUNNER_WATCHDOG: JobHandle<()> =
    JobHandle::new("migration-runner-watchdog", ());
pub(crate) const APPLY_PLATFORM_STACKS: JobHandle<()> = JobHandle::new("apply-platform-stacks", ());
pub(crate) const DEPLOY_EARLY_SERVICES: JobHandle<()> = JobHandle::new("deploy-early-services", ());
pub(crate) const DEPLOY_SERVICES: JobHandle<()> = JobHandle::new("deploy-services", ());

pub(crate) struct CheckArtifactsOutputs {
    /// Whether the matrix service builds binaries.
    pub has_binaries: StepOutput<Flag>,
    /// Whether the matrix service builds lambdas.
    pub has_lambdas: StepOutput<Flag>,
}

/// The step that reads which artifacts the matrix service builds.
pub(crate) const CHECK_ARTIFACTS: StepHandle<CheckArtifactsOutputs> = StepHandle::new(
    "check-artifacts",
    CheckArtifactsOutputs {
        has_binaries: StepOutput::new("check-artifacts", "has_binaries"),
        has_lambdas: StepOutput::new("check-artifacts", "has_lambdas"),
    },
);

pub(crate) struct ProjectNameOutputs {
    /// The matrix service's Pulumi project name.
    pub project_name: StepOutput<Str>,
}

/// The step that resolves the matrix service's Pulumi project.
pub(crate) const PROJECT_NAME: StepHandle<ProjectNameOutputs> = StepHandle::new(
    "project-name",
    ProjectNameOutputs {
        project_name: LocalGetProjectName::project_name_output("project-name"),
    },
);

/// Build the workflow.
pub fn deploy_all_services() -> Workflow {
    Workflow::new("Deploy All Services")
        .on(Event::default()
            .workflow_dispatch(
                WorkflowDispatch::default().add_input(
                    "environment",
                    WorkflowInput::choice(["dev", "prod"])
                        .description("The environment we are deploying to.")
                        .required(true)
                        .default("dev"),
                ),
            )
            .workflow_call(
                WorkflowCall::default()
                    .add_input(
                        "environment",
                        WorkflowInput::string()
                            .description("The environment we are deploying to.")
                            .required(true),
                    )
                    .add_secret(
                        "AWS_ACCESS_KEY",
                        WorkflowCallSecret::default().required(true),
                    )
                    .add_secret(
                        "AWS_SECRET_ACCESS_KEY",
                        WorkflowCallSecret::default().required(true),
                    )
                    .add_secret(
                        "PULUMI_ACCESS_TOKEN",
                        WorkflowCallSecret::default().required(true),
                    )
                    .add_secret("DD_APP_KEY", WorkflowCallSecret::default().required(true))
                    .add_secret("DD_API_KEY", WorkflowCallSecret::default().required(true))
                    .add_secret(
                        "NIX_CACHE_SIGNING_KEY",
                        WorkflowCallSecret::default().required(false),
                    ),
            ))
        .concurrency(
            // Only run 1 deploy-all workflow at a time per environment.
            // Literal prefix: for workflow_call runs `github.workflow` expands
            // to the *caller's* name, which would split dispatches and callers
            // into separate groups and let them race the same Pulumi stacks.
            // Groups are repo-global strings, so the on-push caller shares
            // this group by using the same literal.
            Concurrency::new(format!(
                "deploy-all-services-{}",
                input::<Str>("environment")
            ))
            .cancel_in_progress(false),
        )
        .add_job(SETUP, setup())
        .add_job(
            WARM_BINARIES,
            warm_job(
                "Warm shared binary deps onto sticky disk",
                &SETUP.outputs.binary_services,
                "Warm shared release deps",
                ".#deployCargoArtifacts",
                "Shared release deps realised into /nix/store; committed on job exit.",
            ),
        )
        .add_job(
            WARM_LAMBDAS,
            warm_job(
                "Warm shared lambda deps onto sticky disk",
                &SETUP.outputs.lambda_services,
                "Warm shared lambda dep closure",
                ".#lambdaDeployCargoArtifacts .#callRecordingPreviewFfmpegLayer",
                "Shared lambda deps realised into /nix/store; committed on job exit.",
            ),
        )
        .add_job(BUILD_SERVICE_BINARIES, build_service_binaries())
        .add_job(BUILD_LAMBDA_ARTIFACTS, build_lambda_artifacts())
        .add_job(APPLY_PLATFORM_STACKS, apply_platform_stacks())
        .add_job(MIGRATE_DB, migrate_db())
        .add_job(MIGRATION_RUNNER_WATCHDOG, migration_runner_watchdog())
        .add_job(
            DEPLOY_EARLY_SERVICES,
            deploy_services_job(
                &SETUP.outputs.early_services,
                vec![APPLY_PLATFORM_STACKS.to_string()],
            ),
        )
        .add_job(
            DEPLOY_SERVICES,
            deploy_services_job(
                &SETUP.outputs.later_services,
                vec![
                    APPLY_PLATFORM_STACKS.to_string(),
                    DEPLOY_EARLY_SERVICES.to_string(),
                ],
            ),
        )
        .add_job("deployment-summary", deployment_summary())
}

fn setup() -> Job {
    Job::default()
        .name("Setup Deployment Matrix")
        .runs_on(runners::Runner::TinyNoCache.with_environment_priority(input("environment")))
        .add_output(
            SETUP.outputs.services.name(),
            SET_MATRIX.outputs.services.read(),
        )
        .add_output(
            SETUP.outputs.early_services.name(),
            SET_MATRIX.outputs.early_services.read(),
        )
        .add_output(
            SETUP.outputs.later_services.name(),
            SET_MATRIX.outputs.later_services.read(),
        )
        .add_output(
            SETUP.outputs.binary_services.name(),
            SET_MATRIX.outputs.binary_services.read(),
        )
        .add_output(
            SETUP.outputs.lambda_services.name(),
            SET_MATRIX.outputs.lambda_services.read(),
        )
        .add_step(steps::checkout_v4())
        .add_step(set_matrix())
}

fn set_matrix() -> Step<Run> {
    Step::new("Set deployment matrix")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            cfg=.github/services-config.json
            # Enabled services drive deploy-services; the filtered lists keep each
            # build matrix to only enabled services that produce that artifact, so
            # disabled/unbootstrapped services and empty artifact jobs consume no runners.
            services=$(jq -c '[.services | to_entries[] | select(.value.deploy_enabled != false and .value.bootstrap_pending == null) | .key]' "$cfg")
            binaries=$(jq -c '[.services | to_entries[] | select(.value.deploy_enabled != false and .value.bootstrap_pending == null) | select((.value.deploy_binaries // []) | length > 0) | .key]' "$cfg")
            lambdas=$(jq -c '[.services | to_entries[] | select(.value.deploy_enabled != false and .value.bootstrap_pending == null) | select((.value.deploy_lambdas // []) | length > 0) | .key]' "$cfg")
            # A service listed in another's `deploy_after` deploys first, in its own
            # stage; the rest deploy only once that stage succeeded. A dependency
            # that isn't deployed, or that itself waits for another, is refused.
            refused=$(jq -r --argjson on "$services" '
              .services as $all
              | $all | to_entries[]
              | select(.key as $k | $on | index($k))
              | .key as $k | (.value.deploy_after // [])[] as $d
              | if ($on | index($d)) == null then "\($k) deploys after \($d), which is not deployed"
                elif (($all[$d].deploy_after // []) | length) > 0 then "\($d) deploys first, so it cannot itself deploy after another service"
                else empty end' "$cfg")
            if [[ -n "$refused" ]]; then
              while IFS= read -r line; do echo "::error::$line"; done <<< "$refused"
              exit 1
            fi
            early=$(jq -c --argjson on "$services" '[.services | to_entries[] | select(.key as $k | $on | index($k)) | .value.deploy_after // [] | .[]] | unique' "$cfg")
            later=$(jq -cn --argjson on "$services" --argjson early "$early" '$on - $early')
            echo "matrix=${services}" >> "$GITHUB_OUTPUT"
            echo "early=${early}" >> "$GITHUB_OUTPUT"
            echo "later=${later}" >> "$GITHUB_OUTPUT"
            echo "binaries=${binaries}" >> "$GITHUB_OUTPUT"
            echo "lambdas=${lambdas}" >> "$GITHUB_OUTPUT"
            echo "All services: ${services}"
            echo "Deployed first: ${early}"
            echo "Deployed after them: ${later}"
            echo "With binaries: ${binaries}"
            echo "With lambdas: ${lambdas}"
        "#})
        .id(SET_MATRIX.id())
}

/// Warm one shared dep closure onto the /nix sticky disk, then push it to the
/// S3 binary cache so every matrix job that drew a cold/stale volume from the
/// pool can substitute it instead of rebuilding. The two warm jobs run in
/// parallel and each build matrix depends only on its own warm job, so a slow
/// lambda-closure warm never blocks binary builds and vice versa. The /nix
/// cache volume is provided by Namespace's native Nix integration.
fn warm_job(
    name: &str,
    gate: &JobOutput<Str>,
    build_step_name: &str,
    targets: &str,
    done_msg: &str,
) -> Job {
    let quoted_targets = targets
        .split_whitespace()
        .map(|t| format!("\"{t}\""))
        .collect::<Vec<_>>()
        .join(" ");
    Job::default()
        .name(name)
        .needs(vec![SETUP.to_string()])
        .cond(gate.read().ne("[]"))
        .runs_on(runners::Runner::Mid.with_environment_priority(input("environment")))
        .add_step(steps::checkout_v4())
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix_with_cache())
        .add_step(steps::nix_build(build_step_name, &quoted_targets, done_msg))
        .add_step(steps::push_nix_cache(targets))
        .add_step(steps::teardown_nix())
}

/// Base for the per-service build matrix jobs: clones the warm /nix cache
/// volume populated by the matching warm job, so only each service's own
/// crate compiles. No max-parallel:
/// runners autoscale, so all services build concurrently.
fn build_job(name: &str, warm_job: &JobHandle<()>, gate: &JobOutput<Str>) -> Job {
    Job::default()
        .name(name)
        .needs(vec![SETUP.to_string(), warm_job.to_string()])
        .cond(gate.read().ne("[]"))
        .runs_on(runners::Runner::Mid.with_environment_priority(input("environment")))
        .strategy(Strategy {
            fail_fast: Some(false),
            matrix: Some(serde_json::json!({
                "service": serde_json::Value::from(from_json::<Json>(gate.read())),
            })),
            max_parallel: None,
        })
        .add_step(steps::checkout_v4_action().clean(false))
        .add_step(steps::setup_bun_pinned())
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix_with_cache())
}

fn build_service_binaries() -> Job {
    build_job(
        &format!("Build {} binaries", matrix::<Str>("service")),
        &WARM_BINARIES,
        &SETUP.outputs.binary_services,
    )
    .add_step(build_prebuilt_binaries())
    // Pushing the built output is what makes this service a pure substitution
    // next run when it is unchanged, even on a cold volume.
    .add_step(steps::push_nix_cache(&format!(
        ".#deploy-service-binaries-{}",
        matrix::<Str>("service")
    )))
    .add_step(steps::upload_handoff_artifact(
        "prebuilt-binaries.tar.gz",
        matrix("service"),
    ))
    .add_step(steps::teardown_nix())
}

fn build_prebuilt_binaries() -> Step<Run> {
    let script = indoc::indoc! {r#"
        set -euo pipefail
        mkdir -p prebuilt
        # DSS bundles two cargo packages; the hand-written nix.conf leaves
        # max-jobs at 1, which would build them one after the other.
        nix build --max-jobs auto --print-build-logs ".#deploy-service-binaries-${SERVICE}"
        cp -r result/bin/* prebuilt/
        mkdir -p prebuilt/nix-store
        while IFS= read -r store_path; do
          cp -a "$store_path" prebuilt/nix-store/
        done < <(nix-store -qR result)
        touch prebuilt/.keep
        tar -C prebuilt -czf prebuilt-binaries.tar.gz .
        # Receipt: the deploy job logs the same hash on read.
        echo "handoff receipt: $(sha256sum prebuilt-binaries.tar.gz | cut -d' ' -f1) ($(stat -c%s prebuilt-binaries.tar.gz) bytes)"
    "#};
    Step::new("Build prebuilt binaries")
        .run(script)
        .shell("bash")
        .add_env(Env::new("SERVICE", matrix::<Str>("service")))
}

/// Each handler is a crane + cargo-zigbuild nix package. This job builds all
/// of a service's handlers via `nix build .#deploy-lambda-<name>`, cloning the
/// warm lambda /nix disk committed by warm-lambdas. Unchanged handlers are
/// pure cache hits from the Namespace Nix volume (no recompile).
fn build_lambda_artifacts() -> Job {
    build_job(
        &format!("Build {} Lambda artifacts", matrix::<Str>("service")),
        &WARM_LAMBDAS,
        &SETUP.outputs.lambda_services,
    )
    .add_step(build_lambdas())
    .add_step(log_lambda_receipt())
    .add_step(steps::upload_handoff_artifact(
        "lambda-artifacts.tar.gz",
        matrix("service"),
    ))
    .add_step(steps::teardown_nix())
}

fn build_lambdas() -> Step<Run> {
    // The cache env lets the script push the handler out-paths it just built
    // (see the script's push block) — the store-path equivalent of the binary
    // job's push step, minus a second flake evaluation.
    Step::new("Build Lambda artifacts")
        .run(".github/scripts/build-cloud-storage-lambdas-nix.sh")
        .add_env(Env::new("SERVICE", matrix::<Str>("service")))
        .add_env(Env::new("NIX_CACHE_URL", vars::NIX_CACHE_URL))
        .add_env(Env::new(
            "NIX_CACHE_SIGNING_KEY",
            vars::NIX_CACHE_SIGNING_KEY,
        ))
        .add_env(Env::new("AWS_ACCESS_KEY_ID", vars::AWS_ACCESS_KEY))
        .add_env(Env::new(
            "AWS_SECRET_ACCESS_KEY",
            vars::AWS_SECRET_ACCESS_KEY,
        ))
}

fn log_lambda_receipt() -> Step<Run> {
    Step::new("Log handoff receipt")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            # The build script writes lambda-artifacts.tar.gz to the workspace
            # root; the deploy job logs the same hash on read.
            echo "handoff receipt: $(sha256sum lambda-artifacts.tar.gz | cut -d' ' -f1) ($(stat -c%s lambda-artifacts.tar.gz) bytes)"
        "#})
        .shell("bash")
}

/// The migration job's name, which [`migration_runner_watchdog`] looks for.
pub(crate) const MIGRATE_DB_NAME: &str = "Run Database Migrations";
/// [`migration_runner_watchdog`]'s name, which it skips among the jobs it waits for.
pub(crate) const MIGRATION_RUNNER_WATCHDOG_NAME: &str = "Wait for the migration runner";
/// How long the migration may wait for a `db-migrator` runner before the
/// watchdog cancels the deploy.
pub(crate) const MIGRATION_RUNNER_WAIT_MINUTES: u32 = 20;
/// How much longer the watchdog lets the run's other jobs end before it
/// gives up on cancelling and only fails.
pub(crate) const MIGRATION_RUNNER_DRAIN_MINUTES: u32 = 30;

/// The jobs the migration waits for; its watchdog waits for the same.
fn migrate_db_needs() -> Vec<String> {
    vec![
        SETUP.to_string(),
        WARM_BINARIES.to_string(),
        WARM_LAMBDAS.to_string(),
        BUILD_SERVICE_BINARIES.to_string(),
        BUILD_LAMBDA_ARTIFACTS.to_string(),
    ]
}

/// When the migration runs; its watchdog runs then too.
fn migrate_db_cond() -> Expr<Bool> {
    (!cancelled())
        .and(SETUP.outputs.services.read().ne("[]"))
        .and(!all_needs_results().contains("failure"))
        .and(!all_needs_results().contains("cancelled"))
}

/// Runs on the in-VPC `db-migrator` runner, which reaches the databases. It
/// must not build anything there (see [`runners::DB_MIGRATOR`]).
fn migrate_db() -> Job {
    Job::default()
        .name(MIGRATE_DB_NAME)
        .needs(migrate_db_needs())
        .cond(migrate_db_cond())
        .runs_on(runners::DB_MIGRATOR)
        .add_step(steps::checkout_v4_action().sparse_checkout(".github/"))
        .add_step(run_migrations())
}

/// A self-hosted job no runner takes waits a day in the queue, and the deploy
/// with it. Runs beside [`migrate_db`] on Namespace and cancels the run, with
/// an error saying why, when no `db-migrator` runner has taken the migration
/// after [`MIGRATION_RUNNER_WAIT_MINUTES`] (`scripts/migration_runner_watchdog.ts`).
/// The time limit covers that wait and the jobs it lets end first.
fn migration_runner_watchdog() -> Job {
    Job::default()
        .name(MIGRATION_RUNNER_WATCHDOG_NAME)
        .needs(migrate_db_needs())
        .cond(migrate_db_cond())
        .runs_on(runners::Runner::TinyNoCache.with_environment_priority(input("environment")))
        .timeout_minutes(MIGRATION_RUNNER_WAIT_MINUTES + MIGRATION_RUNNER_DRAIN_MINUTES + 10)
        .permissions(Permissions {
            actions: Some(Level::Write),
            ..Default::default()
        })
        .add_step(
            Step::new("Cancel the deploy if no runner takes the migration")
                .run(steps::node_script(include_str!(
                    "scripts/migration_runner_watchdog.ts"
                )))
                .add_env(("GH_TOKEN", github().token()))
                .add_env(("MIGRATION_JOB", MIGRATE_DB_NAME))
                .add_env(("MIGRATION_RUNNER_LABEL", runners::DB_MIGRATOR))
                .add_env(("WATCHDOG_JOB", MIGRATION_RUNNER_WATCHDOG_NAME))
                .add_env(("WAIT_MINUTES", MIGRATION_RUNNER_WAIT_MINUTES.to_string()))
                .add_env(("DRAIN_MINUTES", MIGRATION_RUNNER_DRAIN_MINUTES.to_string())),
        )
}

fn run_migrations() -> Step<Use> {
    LocalMigrateCloudStorageDb::new("Run migrations", input::<Str>("environment")).step()
}

/// The stacks every service reads from, applied before any service deploys:
/// `doppler-projects` (its one stack, `prod`, holds every service's Doppler
/// project, `dev` and `prd` configs and their Secrets Manager syncs) and
/// `internal-pki` for this environment (each internal RPC service's
/// certificate, written to its Doppler config). Both are idempotent: they
/// create a new service's project and certificate on the first deploy that
/// carries it and change nothing after, until a certificate nears renewal.
fn apply_platform_stacks() -> Job {
    Job::default()
        .name("Apply platform stacks")
        .needs(vec![SETUP.to_string()])
        .cond((!cancelled()).and(SETUP.outputs.services.read().ne("[]")))
        .runs_on(runners::Runner::Small.with_environment_priority(input("environment")))
        .add_env(("PULUMI_HOME", "/pulumi"))
        .add_step(steps::checkout_v4())
        .add_step(steps::setup_bun_pinned())
        .add_step(
            Step::new("Install infra dependencies")
                .run("bun install --frozen-lockfile")
                .working_directory(xtask_paths::repo_dir!("infra")),
        )
        .add_step(
            AwsActionsConfigureAwsCredentials::new("Configure AWS credentials", "us-east-1")
                .aws_access_key_id(vars::AWS_ACCESS_KEY)
                .aws_secret_access_key(vars::AWS_SECRET_ACCESS_KEY)
                .step(),
        )
        .add_step(steps::cache_pulumi_plugins())
        .add_step(steps::ensure_pulumi_home_writable())
        .add_step(PulumiActions::new("Install Pulumi").step())
        .add_step(
            Step::new("Apply doppler-projects and internal-pki")
                .run(include_str!("scripts/apply_platform_stacks.sh"))
                .add_env(("ENVIRONMENT", input::<Str>("environment")))
                .add_env(("PULUMI_ACCESS_TOKEN", vars::PULUMI_ACCESS_TOKEN))
                // Pulumi downloads plugins not in the plugin cache (doppler's
                // comes from pulumiverse's GitHub releases) through the GitHub
                // API; without a token that is the runner IP's shared
                // anonymous rate limit, which fails the deploy when spent.
                .add_env(("GITHUB_TOKEN", github().token())),
        )
}

/// Deploys via Pulumi + Docker; AWS auth is via explicit static keys
/// (configure-aws-credentials). PULUMI_HOME is pinned to a fixed path (outside
/// the workspace, which the deploy action's checkout cleans) so the plugins
/// subdir can be backed by a sticky disk; it propagates into the composite
/// action's pulumi step via the job env. One job per stage: `services` is the
/// stage's matrix, and `stage_needs` the jobs it waits for besides the
/// builds and the migration; it runs only when they all succeeded or had
/// nothing to do.
fn deploy_services_job(services: &JobOutput<Str>, stage_needs: Vec<String>) -> Job {
    let mut needs = vec![
        SETUP.to_string(),
        WARM_BINARIES.to_string(),
        WARM_LAMBDAS.to_string(),
        BUILD_SERVICE_BINARIES.to_string(),
        BUILD_LAMBDA_ARTIFACTS.to_string(),
        MIGRATE_DB.to_string(),
    ];
    needs.extend(stage_needs);
    Job::default()
        .name(format!("Deploy {}", matrix::<Str>("service")))
        .needs(needs)
        .cond(
            (!cancelled())
                .and(services.read().ne("[]"))
                .and(MIGRATE_DB.result().eq("success"))
                .and(APPLY_PLATFORM_STACKS.result().eq("success"))
                .and(!all_needs_results().contains("failure"))
                .and(!all_needs_results().contains("cancelled")),
        )
        .runs_on(runners::Runner::Small.with_environment_priority(input("environment")))
        .add_env(("PULUMI_HOME", "/pulumi"))
        .strategy(Strategy {
            fail_fast: Some(false),
            matrix: Some(serde_json::json!({
                "service": serde_json::Value::from(from_json::<Json>(services.read())),
            })),
            max_parallel: None,
        })
        .add_step(steps::checkout_v4())
        .add_step(get_project_name())
        .add_step(check_artifact_config())
        .add_step(steps::download_handoff_artifacts(
            matrix::<Str>("service"),
            CHECK_ARTIFACTS.outputs.has_binaries.read(),
            CHECK_ARTIFACTS.outputs.has_lambdas.read(),
        ))
        .add_step(steps::cache_pulumi_plugins())
        .add_step(steps::ensure_pulumi_home_writable())
        .add_step(deploy_service())
}

fn get_project_name() -> Step<Use> {
    LocalGetProjectName::new("Get project name", matrix::<Str>("service"))
        .step()
        .id(PROJECT_NAME.id())
}

fn check_artifact_config() -> Step<Run> {
    Step::new("Check artifact config")
        .run(indoc::indoc! {r#"
            has_binaries=$(jq -r --arg service "$SERVICE" '((.services[$service].deploy_binaries // []) | length) > 0' .github/services-config.json)
            has_lambdas=$(jq -r --arg service "$SERVICE" '((.services[$service].deploy_lambdas // []) | length) > 0' .github/services-config.json)
            echo "has_binaries=$has_binaries" >> "$GITHUB_OUTPUT"
            echo "has_lambdas=$has_lambdas" >> "$GITHUB_OUTPUT"
        "#})
        .id(CHECK_ARTIFACTS.id())
        .add_env(Env::new("SERVICE", matrix::<Str>("service")))
}

fn deploy_service() -> Step<Use> {
    LocalDeployCloudStoragePulumi::new(
        &format!("Deploy {}", matrix::<Str>("service")),
        vars::AWS_ACCESS_KEY,
        vars::AWS_SECRET_ACCESS_KEY,
        vars::PULUMI_ACCESS_TOKEN,
        PROJECT_NAME.outputs.project_name.read(),
        vars::DD_APP_KEY,
        vars::DD_API_KEY,
    )
    .environment(input::<Str>("environment"))
    .use_namespace_builder("true")
    .prebuilt_binaries_tar(handoff_tar_path(
        &CHECK_ARTIFACTS.outputs.has_binaries,
        "prebuilt-binaries.tar.gz",
    ))
    .lambda_artifacts_tar(handoff_tar_path(
        &CHECK_ARTIFACTS.outputs.has_lambdas,
        "lambda-artifacts.tar.gz",
    ))
    .step()
}

/// The downloaded handoff tar when the service has one, else empty.
fn handoff_tar_path(has: &StepOutput<Flag>, file: &str) -> Expr<Str> {
    has.read().is_set().then_else(
        format(
            &format!("{{0}}/handoff/{file}"),
            [runner().temp().into_ast()],
        ),
        "",
    )
}

fn deployment_summary() -> Job {
    Job::default()
        .name("Deployment Summary")
        .runs_on(runners::Runner::TinyNoCache.with_environment_priority(input("environment")))
        .needs(vec![
            SETUP.to_string(),
            WARM_BINARIES.to_string(),
            WARM_LAMBDAS.to_string(),
            BUILD_SERVICE_BINARIES.to_string(),
            BUILD_LAMBDA_ARTIFACTS.to_string(),
            APPLY_PLATFORM_STACKS.to_string(),
            MIGRATE_DB.to_string(),
            DEPLOY_EARLY_SERVICES.to_string(),
            DEPLOY_SERVICES.to_string(),
        ])
        .cond(always())
        .add_step(steps::checkout_v4())
        .add_step(steps::setup_bun_pinned())
        .add_step(check_deployment_results())
}

fn check_deployment_results() -> Step<Run> {
    Step::new("Check deployment results")
        .run("bun .github/scripts/check-service-deployment-results.ts")
        .shell("bash")
        // The whole `needs` context has no builder.
        .add_env(("DEPLOYMENT_NEEDS", to_json(whole_needs())))
}
