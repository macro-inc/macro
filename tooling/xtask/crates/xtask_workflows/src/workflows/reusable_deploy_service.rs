//! `Reusable Deploy Service` — single-service deploy on the shared
//! namespace + nix + crane pipeline: the same warm sticky-disk nix builds,
//! crane/cargo-zigbuild lambdas, nsc artifact handoff, and Namespace Docker
//! builder used by [`crate::workflows::deploy_all_services`], scoped to one
//! service. Generated into `reusable_deploy_service.yml` (replaces the
//! hand-written `reusable-deploy-service.yml`).
//!
//! deploy-all-services warms a shared dep closure once and fans a build
//! matrix out across it; with a single service there is no fan-out to
//! amortise, so the per-service build realises its own closure directly (the
//! /nix sticky disk still substitutes everything unchanged from prior runs).
//!
//! Like deploy-all-services, the builds read the private S3 nix cache, so a
//! cold /nix volume downloads instead of rebuilding. Only runs on `main` write
//! to it: a dispatch on another branch builds that branch's code, which must
//! never be signed into the cache.

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, StepHandle, StepOutput, Str, cancelled, failure,
    format, github, input, runner,
};
use gh_workflow::{
    Env, Event, Job, Run, Step, Use, Workflow, WorkflowCall, WorkflowCallSecret, WorkflowInput,
};

use crate::workflows::actions::{LocalDeployCloudStoragePulumi, LocalGetProjectName};
use crate::workflows::{runners, steps, vars};

pub(crate) struct SetupOutputs {
    /// Whether the service builds binaries.
    pub has_binaries: JobOutput<Flag>,
    /// Whether the service builds lambdas.
    pub has_lambdas: JobOutput<Flag>,
    /// Whether the service's code reads MacroDB (`uses_macro_db`, default
    /// true), so its deploy waits on MacroDB's migrations.
    pub uses_macro_db: JobOutput<Flag>,
}

/// The job that resolves which artifacts the service builds.
pub(crate) const SETUP: JobHandle<SetupOutputs> = JobHandle::new(
    "setup",
    SetupOutputs {
        has_binaries: JobOutput::new("setup", "has_binaries"),
        has_lambdas: JobOutput::new("setup", "has_lambdas"),
        uses_macro_db: JobOutput::new("setup", "uses_macro_db"),
    },
);

pub(crate) struct CheckOutputs {
    /// Whether the service builds binaries.
    pub has_binaries: StepOutput<Flag>,
    /// Whether the service builds lambdas.
    pub has_lambdas: StepOutput<Flag>,
    /// Whether the service's code reads MacroDB.
    pub uses_macro_db: StepOutput<Flag>,
}

/// The step that writes [`SETUP`]'s outputs.
pub(crate) const CHECK: StepHandle<CheckOutputs> = StepHandle::new(
    "check",
    CheckOutputs {
        has_binaries: StepOutput::new("check", "has_binaries"),
        has_lambdas: StepOutput::new("check", "has_lambdas"),
        uses_macro_db: StepOutput::new("check", "uses_macro_db"),
    },
);

pub(crate) const BUILD_SERVICE_BINARIES: JobHandle<()> =
    JobHandle::new("build-service-binaries", ());
pub(crate) const BUILD_LAMBDA_ARTIFACTS: JobHandle<()> =
    JobHandle::new("build-lambda-artifacts", ());
pub(crate) const CHECK_MIGRATIONS: JobHandle<()> = JobHandle::new("check-migrations", ());

pub(crate) struct ProjectNameOutputs {
    /// The service's Pulumi project name.
    pub project_name: StepOutput<Str>,
}

/// The step that resolves the service's Pulumi project, when no stack name is
/// given.
pub(crate) const PROJECT_NAME: StepHandle<ProjectNameOutputs> = StepHandle::new(
    "project-name",
    ProjectNameOutputs {
        project_name: LocalGetProjectName::project_name_output("project-name"),
    },
);

fn service_name() -> Expr<Str> {
    input("service-name")
}

/// Build the workflow.
pub fn reusable_deploy_service() -> Workflow {
    Workflow::new("Reusable Deploy Service")
        .on(Event::default().workflow_call(
            WorkflowCall::default()
                .add_input(
                    "environment",
                    WorkflowInput::string()
                        .description("The environment to deploy to")
                        .required(true),
                )
                .add_input(
                    "service-name",
                    WorkflowInput::string()
                        .description("The name of the service to deploy")
                        .required(true),
                )
                .add_input(
                    "pulumi-stack-name",
                    WorkflowInput::string()
                        .description("Override pulumi stack name (defaults to service-name)")
                        .required(false),
                )
                .add_input(
                    "use-docker",
                    WorkflowInput::boolean()
                        .description("Whether to setup docker")
                        .required(false)
                        .default(true),
                )
                .add_input(
                    "use-lfs",
                    WorkflowInput::boolean()
                        .description("Whether to checkout LFS content")
                        .required(false)
                        .default(false),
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
        .add_job(SETUP, setup())
        .add_job(BUILD_SERVICE_BINARIES, build_service_binaries())
        .add_job(BUILD_LAMBDA_ARTIFACTS, build_lambda_artifacts())
        .add_job(CHECK_MIGRATIONS, check_migrations())
        .add_job("deploy", deploy())
}

/// Resolve which artifact kinds this service produces so the heavy nix build
/// jobs only spin up a Namespace runner + /nix volume when there's something
/// to build (mirrors deploy-all-services' matrix filtering, for one service).
///
/// It also refuses a service still awaiting bootstrap (`bootstrap_pending`),
/// unless the target environment is one of its `bootstrapped_environments`:
/// a service can go live in dev by this manual deploy while every automatic
/// deploy keeps skipping it and prod stays refused.
fn setup() -> Job {
    Job::default()
        .name(format!("Check {} artifacts", service_name()))
        .runs_on(runners::Runner::TinyNoCache.with_environment_priority(input("environment")))
        .add_output(
            SETUP.outputs.has_binaries.name(),
            CHECK.outputs.has_binaries.read(),
        )
        .add_output(
            SETUP.outputs.has_lambdas.name(),
            CHECK.outputs.has_lambdas.read(),
        )
        .add_output(
            SETUP.outputs.uses_macro_db.name(),
            CHECK.outputs.uses_macro_db.read(),
        )
        .add_step(steps::checkout_v4_action().sparse_checkout(".github/"))
        .add_step(check_artifact_config())
}

fn check_artifact_config() -> Step<Run> {
    Step::new("Check artifact config")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            cfg=.github/services-config.json
            if jq -e --arg service "$SERVICE" '.services[$service].bootstrap_pending != null' "$cfg" > /dev/null; then
              reason=$(jq -r --arg service "$SERVICE" '.services[$service].bootstrap_pending' "$cfg")
              if jq -e --arg service "$SERVICE" --arg environment "$ENVIRONMENT" '.services[$service].bootstrapped_environments // [] | any(. == $environment)' "$cfg" > /dev/null; then
                echo "::notice::Deploying $SERVICE to $ENVIRONMENT, one of its bootstrapped_environments; automatic deploys still skip it: $reason"
              else
                echo "::error::Cannot deploy $SERVICE to $ENVIRONMENT before bootstrap: $reason"
                exit 1
              fi
            fi
            has_binaries=$(jq -r --arg service "$SERVICE" '((.services[$service].deploy_binaries // []) | length) > 0' "$cfg")
            has_lambdas=$(jq -r --arg service "$SERVICE" '((.services[$service].deploy_lambdas // []) | length) > 0' "$cfg")
            uses_macro_db=$(jq -r --arg service "$SERVICE" '.services[$service].uses_macro_db != false' "$cfg")
            echo "has_binaries=$has_binaries" >> "$GITHUB_OUTPUT"
            echo "has_lambdas=$has_lambdas" >> "$GITHUB_OUTPUT"
            echo "uses_macro_db=$uses_macro_db" >> "$GITHUB_OUTPUT"
            echo "service=$SERVICE binaries=$has_binaries lambdas=$has_lambdas uses_macro_db=$uses_macro_db"
        "#})
        .id(CHECK.id())
        .add_env(Env::new("SERVICE", service_name()))
        .add_env(Env::new("ENVIRONMENT", input::<Str>("environment")))
}

/// Base for the two Nix build jobs using Namespace's warm `/nix` volume.
fn build_job(name: &str, gate: &JobOutput<Flag>) -> Job {
    Job::default()
        .name(name)
        .needs(vec![SETUP.to_string()])
        .cond(gate.read().is_set())
        .runs_on(runners::Runner::Mid.with_environment_priority(input("environment")))
        .add_step(steps::checkout_v4_action().clean(false))
        .add_step(steps::setup_bun_pinned())
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix_with_cache())
}

/// Only a run on `main` signs what it built into the S3 nix cache.
fn on_main() -> Expr<Bool> {
    github().git_ref().eq("refs/heads/main")
}

/// The signing key on `main`, empty elsewhere, for scripts that push when
/// it is set.
fn signing_key_on_main() -> Expr<Str> {
    on_main().then_else(vars::NIX_CACHE_SIGNING_KEY, "")
}

pub(crate) struct BuildInputsOutputs {
    /// The realised build inputs to push, space-separated.
    pub paths: StepOutput<Str>,
}

/// The step that lists the build inputs worth caching.
pub(crate) const BUILD_INPUTS: StepHandle<BuildInputsOutputs> = StepHandle::new(
    "build-inputs",
    BuildInputsOutputs {
        paths: StepOutput::new("build-inputs", "paths"),
    },
);

fn build_service_binaries() -> Job {
    build_job(
        &format!("Build {} binaries", service_name()),
        &SETUP.outputs.has_binaries,
    )
    .add_step(build_prebuilt_binaries())
    .add_step(collect_build_inputs().if_condition(on_main()))
    // The service's output makes an unchanged service a pure substitution
    // next run; the deps and build inputs let a changed one compile only
    // its own crates, even on a cold volume.
    .add_step(
        steps::push_nix_cache(&format!(
            ".#deployCargoArtifacts .#deploy-service-binaries-{} {}",
            service_name(),
            BUILD_INPUTS.outputs.paths.read()
        ))
        .if_condition(on_main())
        // A stuck upload must not hold or fail the deploy.
        .timeout_minutes(15u32)
        .continue_on_error(true),
    )
    .add_step(steps::upload_handoff_artifact(
        "prebuilt-binaries.tar.gz",
        service_name(),
    ))
    .add_step(steps::teardown_nix())
}

/// The store paths a changed service rebuilds from on a cold volume besides
/// the deps: the vendored crate sources, the Rust toolchain and the code-mode
/// assets. Only paths this run already realised are listed, so pushing them
/// builds nothing.
fn collect_build_inputs() -> Step<Run> {
    Step::new("Collect build inputs for the nix cache")
        .run(indoc::indoc! {r#"
            set -uo pipefail
            # The cache is an optimization: a failed lookup only pushes less.
            mapfile -t candidates < <(
              nix eval --raw .#deployCargoArtifacts --apply 'deps: builtins.concatStringsSep "\n" ([ (toString deps.cargoVendorDir) ] ++ map toString (builtins.filter (input: builtins.match "rust-[0-9].*" (input.name or "") != null) deps.nativeBuildInputs))' \
                || echo "::warning::could not list the deps' build inputs" >&2
              echo
              nix eval --raw .#code-mode-assets.outPath \
                || echo "::warning::could not find the code-mode assets" >&2
              echo
            )
            paths=()
            for path in $(printf '%s\n' "${candidates[@]}" | sort -u); do
              if [[ -e "$path" ]]; then paths+=("$path"); fi
            done
            echo "build inputs to cache: ${paths[*]}"
            echo "paths=${paths[*]}" >> "$GITHUB_OUTPUT"
        "#})
        .id(BUILD_INPUTS.id())
        .shell("bash")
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
        .add_env(Env::new("SERVICE", service_name()))
}

/// Each handler is a crane + cargo-zigbuild nix package; the build script
/// runs `nix build .#deploy-lambda-<name>` for the service's handlers.
/// Unchanged handlers are pure cache hits (substituted from the /nix disk or
/// the Namespace Nix cache volume).
fn build_lambda_artifacts() -> Job {
    build_job(
        &format!("Build {} Lambda artifacts", service_name()),
        &SETUP.outputs.has_lambdas,
    )
    .add_step(build_lambdas())
    .add_step(log_lambda_receipt())
    .add_step(steps::upload_handoff_artifact(
        "lambda-artifacts.tar.gz",
        service_name(),
    ))
    .add_step(steps::teardown_nix())
}

fn build_lambdas() -> Step<Run> {
    // The script pushes the handlers it built when both cache values are
    // set; off `main` the key is empty, so it skips the push.
    Step::new("Build Lambda artifacts")
        .run(".github/scripts/build-cloud-storage-lambdas-nix.sh")
        .add_env(Env::new("SERVICE", service_name()))
        .add_env(Env::new("NIX_CACHE_URL", vars::NIX_CACHE_URL))
        .add_env(Env::new("NIX_CACHE_SIGNING_KEY", signing_key_on_main()))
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

/// Only code that reads MacroDB waits on its migrations: a service with its
/// own database (`uses_macro_db: false`) skips the check.
fn check_migrations() -> Job {
    steps::check_macro_db_migrations_job(
        &format!("Check {} migrations are applied", service_name()),
        &SETUP,
        SETUP
            .outputs
            .has_binaries
            .read()
            .is_set()
            .or(SETUP.outputs.has_lambdas.read().is_set())
            .and(SETUP.outputs.uses_macro_db.read().is_set()),
    )
}

/// A build or migration-check job is skipped when it does not apply to the
/// service (and a service may legitimately have neither binaries nor lambdas).
/// Proceed as long as nothing actually failed or was cancelled — skipped needs
/// are expected here.
/// Deploys via Pulumi + Docker; AWS auth is via explicit static keys.
fn deploy() -> Job {
    Job::default()
        .name(format!("Deploy {}", service_name()))
        .needs(vec![
            SETUP.to_string(),
            BUILD_SERVICE_BINARIES.to_string(),
            BUILD_LAMBDA_ARTIFACTS.to_string(),
            CHECK_MIGRATIONS.to_string(),
        ])
        .cond((!failure()).and(!cancelled()))
        .runs_on(runners::Runner::Small.with_environment_priority(input("environment")))
        .add_env(("PULUMI_HOME", "/pulumi"))
        .add_step(steps::checkout_v4())
        .add_step(get_project_name())
        .add_step(steps::download_handoff_artifacts(
            service_name(),
            SETUP.outputs.has_binaries.read(),
            SETUP.outputs.has_lambdas.read(),
        ))
        .add_step(steps::cache_pulumi_plugins())
        .add_step(steps::ensure_pulumi_home_writable())
        .add_step(deploy_service())
}

fn get_project_name() -> Step<Use> {
    LocalGetProjectName::new("Get project name", service_name())
        .step()
        .id(PROJECT_NAME.id())
        .if_condition(input::<Str>("pulumi-stack-name").eq(""))
}

fn deploy_service() -> Step<Use> {
    LocalDeployCloudStoragePulumi::new(
        &format!("Deploy {}", service_name()),
        vars::AWS_ACCESS_KEY,
        vars::AWS_SECRET_ACCESS_KEY,
        vars::PULUMI_ACCESS_TOKEN,
        input::<Str>("pulumi-stack-name").or_else(PROJECT_NAME.outputs.project_name.read()),
        vars::DD_APP_KEY,
        vars::DD_API_KEY,
    )
    .environment(input::<Str>("environment"))
    .use_namespace_builder("true")
    .use_docker(input::<Bool>("use-docker"))
    .use_lfs(input::<Bool>("use-lfs"))
    .prebuilt_binaries_tar(handoff_tar_path(
        &SETUP.outputs.has_binaries,
        "prebuilt-binaries.tar.gz",
    ))
    .lambda_artifacts_tar(handoff_tar_path(
        &SETUP.outputs.has_lambdas,
        "lambda-artifacts.tar.gz",
    ))
    .step()
}

/// The downloaded handoff tar when the service has one, else empty.
fn handoff_tar_path(has: &JobOutput<Flag>, file: &str) -> Expr<Str> {
    has.read().is_set().then_else(
        format(
            &format!("{{0}}/handoff/{file}"),
            [runner().temp().into_ast()],
        ),
        "",
    )
}

#[cfg(test)]
mod test {
    use super::*;

    /// Both builds read the binary cache, and every step that could sign into
    /// it does so only on `main`.
    #[test]
    fn deploy_builds_read_the_nix_cache_and_write_it_only_from_main() {
        let yaml = reusable_deploy_service()
            .to_string()
            .expect("workflow yaml");
        let root: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("parsed yaml");
        let jobs = root["jobs"].as_mapping().expect("jobs");

        for job in ["build-service-binaries", "build-lambda-artifacts"] {
            let steps = jobs[job]["steps"].as_sequence().expect("steps");
            assert!(
                steps
                    .iter()
                    .any(|step| step["with"]["nix-cache-url"].as_str()
                        == Some(vars::NIX_CACHE_URL.to_string().as_str())),
                "{job} reads the nix cache: {yaml}"
            );
        }

        let mut signing_steps = 0;
        for (name, job) in jobs {
            for step in job["steps"].as_sequence().into_iter().flatten() {
                let Some(key) = step["env"]["NIX_CACHE_SIGNING_KEY"].as_str() else {
                    continue;
                };
                signing_steps += 1;
                assert!(
                    step["if"].as_str() == Some(on_main().ast().to_string().as_str())
                        || key == signing_key_on_main().to_string(),
                    "{name:?} signs off main: {step:?}"
                );
            }
        }
        assert_eq!(signing_steps, 2, "{yaml}");
    }

    /// Runs the setup step against `config` for `service` in `environment`:
    /// whether it passed, and the outputs it wrote.
    fn run_setup(
        config: &serde_json::Value,
        service: &str,
        environment: &str,
    ) -> (bool, std::collections::BTreeMap<String, String>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".github")).unwrap();
        std::fs::write(
            dir.path().join(".github/services-config.json"),
            config.to_string(),
        )
        .unwrap();
        let output_path = dir.path().join("output");
        std::fs::write(&output_path, "").unwrap();
        let output = std::process::Command::new("bash")
            .args(["-c", &check_artifact_config().value.run.unwrap()])
            .current_dir(dir.path())
            .env("GITHUB_OUTPUT", &output_path)
            .env("SERVICE", service)
            .env("ENVIRONMENT", environment)
            .output()
            .unwrap();
        let outputs = std::fs::read_to_string(output_path)
            .unwrap()
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        (output.status.success(), outputs)
    }

    /// A service awaiting bootstrap deploys by hand only to the environments
    /// it lists as bootstrapped; a ready service deploys anywhere.
    #[test]
    fn manual_deploys_reach_only_bootstrapped_environments() {
        let config = serde_json::json!({"services": {
            "ready": {"deploy_binaries": ["ready"]},
            "pending": {"bootstrap_pending": "prod not set up", "deploy_binaries": ["pending"]},
            "dev-only": {
                "bootstrap_pending": "prod not set up",
                "bootstrapped_environments": ["dev"],
                "deploy_binaries": ["dev_only"]
            }
        }});
        for (service, environment, proceeds) in [
            ("ready", "dev", true),
            ("ready", "prod", true),
            ("pending", "dev", false),
            ("pending", "prod", false),
            ("dev-only", "dev", true),
            ("dev-only", "prod", false),
        ] {
            let (passed, outputs) = run_setup(&config, service, environment);
            assert_eq!(passed, proceeds, "{service} to {environment}");
            if proceeds {
                assert_eq!(outputs["has_binaries"], "true", "{service}");
            } else {
                assert!(outputs.is_empty(), "{service}: {outputs:?}");
            }
        }
    }

    /// The real inventory lets connector-service go to dev by hand, never
    /// prod, and its deploy skips the MacroDB migration check.
    #[test]
    fn connector_service_deploys_to_dev_only_without_the_macro_db_check() {
        let config: serde_json::Value = serde_json::from_slice(
            &std::fs::read(xtask_paths::repo_root().join(".github/services-config.json")).unwrap(),
        )
        .unwrap();
        let (passed, outputs) = run_setup(&config, "connector-service", "dev");
        assert!(passed);
        assert_eq!(outputs["uses_macro_db"], "false");
        assert!(!run_setup(&config, "connector-service", "prod").0);

        let (passed, outputs) = run_setup(&config, "authentication-service", "prod");
        assert!(passed);
        assert_eq!(outputs["uses_macro_db"], "true");
    }

    /// The migration check runs only for code that reads MacroDB, and a
    /// skipped check does not stop the deploy.
    #[test]
    fn the_migration_check_is_skipped_for_services_with_their_own_database() {
        let yaml = reusable_deploy_service()
            .to_string()
            .expect("workflow yaml");
        let root: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("parsed yaml");
        let jobs = &root["jobs"];
        let check = jobs[CHECK_MIGRATIONS.id()]["if"].as_str().unwrap();
        assert!(
            check.contains("needs.setup.outputs.uses_macro_db == 'true'"),
            "{check}"
        );
        assert_eq!(
            jobs["setup"]["outputs"]["uses_macro_db"].as_str(),
            Some("${{ steps.check.outputs.uses_macro_db }}")
        );
        let deploy = &jobs["deploy"];
        assert!(
            deploy["needs"]
                .as_sequence()
                .unwrap()
                .contains(&CHECK_MIGRATIONS.id().into())
        );
        assert_eq!(deploy["if"].as_str(), Some("!failure() && !cancelled()"));
    }
}
