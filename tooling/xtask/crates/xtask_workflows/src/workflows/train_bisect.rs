//! `Main Train · Bisect` — warm-cache cloud bisector (`train_bisect.yml`).
//!
//! Dispatched manually (`just train-bisect`), from a failure event's
//! `bisect_command`, or by a repair agent when a multi-commit batch turns red.
//! Runs on the same warm Namespace runner profile and mounted cache volumes as
//! the failing lane (`target/`, `node_modules`, `/nix`, and remote `sccache`
//! stay warm across every bisect step), confirms the transition boundary twice
//! to reject flaky tests, and broadcasts `macro.ci.culprit_identified.v1`.

use gh_workflow::expr::typed::{
    JobHandle, JobOutput, StepHandle, StepOutput, Str, always, github, input,
};
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Step, Workflow, WorkflowDispatch, WorkflowInput,
};

use crate::workflows::actions::LocalSetupReqsWeb;
use crate::workflows::steps::FluentBuilder;
use crate::workflows::{code_check_cloud_storage, post_merge_train, runners, steps, vars};

pub(crate) const FILE: &str = "train_bisect.yml";
pub(crate) const NAME: &str = "Main Train · Bisect";

struct BisectOutputs {
    culprit_sha: JobOutput<Str>,
    parent_sha: JobOutput<Str>,
}

const BISECT_RUST: JobHandle<BisectOutputs> = JobHandle::new(
    "bisect-rust",
    BisectOutputs {
        culprit_sha: JobOutput::new("bisect-rust", "culprit_sha"),
        parent_sha: JobOutput::new("bisect-rust", "parent_sha"),
    },
);

const BISECT_WEB: JobHandle<BisectOutputs> = JobHandle::new(
    "bisect-web-static",
    BisectOutputs {
        culprit_sha: JobOutput::new("bisect-web-static", "culprit_sha"),
        parent_sha: JobOutput::new("bisect-web-static", "parent_sha"),
    },
);

struct RunStepOutputs {
    culprit_sha: StepOutput<Str>,
    parent_sha: StepOutput<Str>,
}

const RUN_BISECT: StepHandle<RunStepOutputs> = StepHandle::new(
    "bisect",
    RunStepOutputs {
        culprit_sha: StepOutput::new("bisect", "culprit_sha"),
        parent_sha: StepOutput::new("bisect", "parent_sha"),
    },
);

const LANES_TS: &str = include_str!("scripts/post_merge_lanes.ts");
const REPORT_TS: &str = include_str!("scripts/post_merge_report.ts");

pub fn train_bisect() -> Workflow {
    Workflow::new(NAME)
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_dispatch(
            WorkflowDispatch::default()
                .add_input(
                    "lane",
                    WorkflowInput::choice(["static", "web", "rust", "e2e"])
                        .description("Lane that failed")
                        .required(true),
                )
                .add_input(
                    "good_sha",
                    WorkflowInput::string()
                        .description("Known passing ancestor commit SHA (40-char)")
                        .required(true),
                )
                .add_input(
                    "bad_sha",
                    WorkflowInput::string()
                        .description("Failing commit SHA (40-char)")
                        .required(true),
                )
                .add_input(
                    "test_filter",
                    WorkflowInput::string()
                        .description("Failing test path, nextest filter, or static check (fmt|clippy|typecheck|biome|checks)")
                        .required(true),
                ),
        ))
        // One bisection per lane+bad_sha so duplicate agent triggers coalesce.
        .concurrency(
            Concurrency::new(format!(
                "train-bisect-{}-{}",
                input::<Str>("lane"),
                input::<Str>("bad_sha")
            ))
            .cancel_in_progress(false),
        )
        .map(vars::with_global_env)
        .add_job(BISECT_RUST, bisect_rust_job())
        .add_job(BISECT_WEB, bisect_web_static_job())
        .add_job("broadcast", broadcast_job())
}

fn bisect_step() -> Step<gh_workflow::Run> {
    Step::new("Run warm-cache first-parent bisect")
        .run(include_str!("scripts/train_bisect.sh"))
        .id(RUN_BISECT.id())
        .shell("bash")
        .add_env(("LANE", input::<Str>("lane")))
        .add_env(("GOOD_SHA", input::<Str>("good_sha")))
        .add_env(("BAD_SHA", input::<Str>("bad_sha")))
        .add_env(("TEST_FILTER", input::<Str>("test_filter")))
}

fn bisect_rust_job() -> Job {
    let rust_cache_tag = post_merge_train::on_trusted_train_ref()
        .then_else(vars::MAIN_TESTS_CACHE_TAG, vars::CI_CACHE_TAG)
        .to_string();
    let rust_sccache = post_merge_train::on_trusted_train_ref()
        .then_else(vars::MAIN_TESTS_CACHE_TAG, vars::CI_SCCACHE_NAME)
        .to_string();
    let local_code_mode = post_merge_train::on_trusted_train_ref().then_else("true", "");

    Job::default()
        .name("Bisect Rust lane")
        .cond(input::<Str>("lane").eq("rust"))
        .timeout_minutes(45u32)
        .runs_on(runners::Runner::Large.with_cache_tag(&rust_cache_tag))
        .add_output(
            BISECT_RUST.outputs.culprit_sha.name(),
            RUN_BISECT.outputs.culprit_sha.read(),
        )
        .add_output(
            BISECT_RUST.outputs.parent_sha.name(),
            RUN_BISECT.outputs.parent_sha.read(),
        )
        .add_env(("NEXTEST_TEST_THREADS", vars::NEXTEST_TEST_THREADS))
        .add_env(("REDIS_URI", "redis://127.0.0.1:6379"))
        .add_env(("SCCACHE_IDLE_TIMEOUT", "0"))
        .map(code_check_cloud_storage::with_test_compile_env)
        .add_service("postgres", code_check_cloud_storage::postgres_service())
        .add_service("redis", code_check_cloud_storage::redis_service())
        .add_step(steps::checkout_action(true, false).step())
        .add_step(steps::mount_cache_volume())
        .add_step(steps::reuse_cargo_target())
        .add_step(steps::setup_nix())
        .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
        .add_step(steps::configure_namespace_sccache_named(rust_sccache))
        .add_step(steps::start_sccache_server())
        .add_step(steps::code_mode_assets().add_env(("CODE_MODE_ASSETS_LOCAL", local_code_mode)))
        .add_step(code_check_cloud_storage::configure_postgres())
        .add_step(code_check_cloud_storage::prepare_tests())
        .add_step(bisect_step())
        .add_step(steps::show_sccache_stats())
        .add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

fn bisect_web_static_job() -> Job {
    let main_tag = input::<Str>("lane")
        .eq("e2e")
        .then_else(vars::TRAIN_E2E_CACHE_TAG, vars::MAIN_TESTS_WEB_CACHE_TAG);
    let cache_tag = post_merge_train::on_trusted_train_ref()
        .then_else(main_tag, vars::WEB_CI_CACHE_TAG)
        .to_string();
    let install_playwright = input::<Str>("lane").eq("e2e").then_else("true", "false");

    Job::default()
        .name("Bisect Web / E2E / Static lane")
        .cond(input::<Str>("lane").ne("rust"))
        .timeout_minutes(40u32)
        .runs_on(runners::Runner::Mid.with_cache_tag(&cache_tag))
        .add_output(
            BISECT_WEB.outputs.culprit_sha.name(),
            RUN_BISECT.outputs.culprit_sha.read(),
        )
        .add_output(
            BISECT_WEB.outputs.parent_sha.name(),
            RUN_BISECT.outputs.parent_sha.read(),
        )
        .add_step(steps::checkout_action(true, false).step())
        .add_step(steps::mount_web_cache_volume(true))
        .add_step(steps::setup_nix())
        .add_step(
            LocalSetupReqsWeb::new("Setup Prereqs")
                .playwright(install_playwright)
                .step()
                .timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES),
        )
        .add_step(bisect_step())
        .add_step(steps::teardown_nix())
}

fn broadcast_job() -> Job {
    let culprit = BISECT_RUST.outputs.culprit_sha.read().ne("").then_else(
        BISECT_RUST.outputs.culprit_sha.read(),
        BISECT_WEB.outputs.culprit_sha.read(),
    );
    let parent = BISECT_RUST.outputs.parent_sha.read().ne("").then_else(
        BISECT_RUST.outputs.parent_sha.read(),
        BISECT_WEB.outputs.parent_sha.read(),
    );

    Job::default()
        .name("Broadcast culprit event")
        .needs(vec![BISECT_RUST.to_string(), BISECT_WEB.to_string()])
        .cond(
            always().and(
                BISECT_RUST.outputs.culprit_sha.read().ne("").or(BISECT_WEB
                    .outputs
                    .culprit_sha
                    .read()
                    .ne("")),
            ),
        )
        .runs_on(runners::GITHUB_LINUX)
        .timeout_minutes(5u32)
        .permissions(Permissions {
            contents: Some(Level::Write),
            ..Default::default()
        })
        .add_step(
            Step::new("Emit macro.ci.culprit_identified.v1")
                .run(steps::node_script(&post_merge_train::embed_ts(&[
                    LANES_TS, REPORT_TS,
                ])))
                .shell("bash")
                .add_env(("REPORT_MODE", "bisect"))
                .add_env(("GH_TOKEN", github().token()))
                .add_env(("TRAIN_LANE", input::<Str>("lane")))
                .add_env(("BISECT_GOOD_SHA", input::<Str>("good_sha")))
                .add_env(("BISECT_BAD_SHA", input::<Str>("bad_sha")))
                .add_env(("BISECT_CULPRIT_SHA", culprit))
                .add_env(("BISECT_PARENT_SHA", parent))
                .add_env(("BISECT_TEST_FILTER", input::<Str>("test_filter")))
                .add_env((
                    "POST_MERGE_EVENT_WEBHOOK_URL",
                    vars::POST_MERGE_EVENT_WEBHOOK_URL,
                ))
                .add_env((
                    "POST_MERGE_EVENT_WEBHOOK_TOKEN",
                    vars::POST_MERGE_EVENT_WEBHOOK_TOKEN,
                ))
                .add_env((
                    "MACRO_BUILD_ALERT_WEBHOOK_URL",
                    vars::MACRO_BUILD_ALERT_WEBHOOK_URL,
                ))
                .add_env((
                    "MACRO_BUILD_ALERT_BOT_TOKEN",
                    vars::MACRO_BUILD_ALERT_BOT_TOKEN,
                )),
        )
}
