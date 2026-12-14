//! Post-merge CI train: one stateless coordinator (`train_coordinator.yml`)
//! and four genuinely independent CI lanes (`train_static.yml`, `train_web.yml`,
//! `train_rust.yml`, `train_e2e.yml`).
//!
//! Design invariants:
//! - Engineers and agents merge PRs or push directly to `main` without waiting
//!   for pre-merge CI.
//! - The coordinator pins `refs/heads/train/checkpoint` to one commit until
//!   every gating lane records an immutable `train/<lane>` commit status on it.
//! - Unaffected lanes carry forward from the newest verified ancestor via
//!   blobless two-tree `git diff-tree` with zero runner spend.
//! - Fast lanes (`static`, `web`) look ahead on `main` (`mode=feedback`) while
//!   slower lanes finish; their commit statuses are reused automatically when
//!   `train/checkpoint` rolls forward to that SHA.
//! - When all four lanes pass on the checkpoint (and `POST_MERGE_TRAIN_HOLD` is
//!   not `true`), `last-green` advances monotonically via GraphQL CAS, driving
//!   automatic dev deploys from `deploy_on_push.yml`.
//! - Every failure or timeout broadcasts a structured machine-readable event
//!   (`macro.ci.lane_failed.v1`) via `repository_dispatch`, optional
//!   `POST_MERGE_EVENT_WEBHOOK_URL`, and deduplicated Macro Alerts.

use std::collections::BTreeSet;

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, StepHandle, Str, always, cancelled, github, input,
    needs, runner, steps as steps_context,
};
use gh_workflow::{
    CallJob, Concurrency, Event, Job, Level, Permissions, Push, Schedule, Step, Workflow,
    WorkflowDispatch, WorkflowInput, WorkflowRun, WorkflowRunType,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::{
    ActionsDownloadArtifact, CallCargoDeny, CallCargoWorkspaceDependencyCheck,
    CallCheckDeployNixSources, CallCheckGenerated, CallCheckNodeModulesNix,
    CallCheckTauriLockfiles, CallCheckTeammateRuntimeVersion, CallCloudStorageTests,
    CallCodeCheckAnalyticsProxy, CallCodeCheckConventions, CallCodeCheckInfra, CallCodeCheckProto,
    CallCodeCheckRepository, CallCodeCheckTranscription, CallObservabilityAws,
    CallObservabilityCluster, CallObservabilityImage, CallSdkCheck, CallWebAppTests,
    DornyPathsFilter,
};
use crate::workflows::{
    cargo_deny, cargo_workspace_dependency_check, check_deploy_nix_sources, check_generated,
    check_node_modules_nix, check_tauri_lockfiles, check_teammate_runtime_version,
    code_check_analytics_proxy, code_check_cloud_storage, code_check_conventions, code_check_infra,
    code_check_proto, code_check_transcription, observability_aws, observability_cluster,
    observability_image, runners, sdk_check,
    steps::{self, FluentBuilder},
    vars, web_app_check_main,
};

#[cfg(test)]
mod test;

pub(crate) const COORDINATOR_FILE: &str = "train_coordinator.yml";
pub(crate) const COORDINATOR_NAME: &str = "Main Train · Coordinator";

pub(crate) const STATIC_FILE: &str = "train_static.yml";
pub(crate) const STATIC_NAME: &str = "Main Train · Static";

pub(crate) const WEB_FILE: &str = "train_web.yml";
pub(crate) const WEB_NAME: &str = "Main Train · Web";

pub(crate) const RUST_FILE: &str = "train_rust.yml";
pub(crate) const RUST_NAME: &str = "Main Train · Rust";

pub(crate) const E2E_FILE: &str = "train_e2e.yml";
pub(crate) const E2E_NAME: &str = "Main Train · E2E";

/// 5-minute level-triggered reconciliation timer (catches dropped webhooks /
/// stuck runs without polling loops).
const RECONCILE_SCHEDULE: &str = "*/5 * * * *";
/// 03:03 UTC nightly defense-in-depth full sweep (off the 5-minute mark and off
/// the top-of-hour scheduler spike).
const NIGHTLY_SWEEP_SCHEDULE: &str = "3 3 * * *";

const REPORTER_JOB_NAME: &str = "Report lane verdict";
const REPORTS_PATTERN: &str = "main-tests-report-*";

const LANES_TS: &str = include_str!("scripts/post_merge_lanes.ts");
const COORDINATOR_TS: &str = include_str!("scripts/post_merge_coordinator.ts");
const REPORT_TS: &str = include_str!("scripts/post_merge_report.ts");

/// True when the repository has opted into the post-merge train (`shadow` or
/// `active`). Used by both `train_coordinator` and `main_tests` so the legacy
/// monolithic suite never duplicates the 4 train lanes.
pub(crate) fn train_enabled() -> Expr<Bool> {
    vars::POST_MERGE_TRAIN
        .expr()
        .eq("shadow")
        .or(vars::POST_MERGE_TRAIN.expr().eq("active"))
}

/// True when the train is fully active: dev deploys from `last-green` and
/// same-repo PRs are unblocked without pre-merge `PR CI`.
pub(crate) fn train_active() -> Expr<Bool> {
    vars::POST_MERGE_TRAIN.expr().eq("active")
}

/// Bundle `post_merge_lanes.ts` with a consumer module (`post_merge_coordinator.ts`
/// or `post_merge_report.ts`) into one standalone TypeScript module for
/// `node --input-type=module-typescript`. Strips relative `./post_merge_lanes.ts`
/// imports and hoists `node:*` imports cleanly to the top.
pub(crate) fn embed_ts(modules: &[&str]) -> String {
    let mut node_imports: Vec<String> = Vec::new();
    let mut seen_imports: BTreeSet<String> = BTreeSet::new();
    let mut bodies: Vec<String> = Vec::new();

    for source in modules {
        let mut body_lines: Vec<&str> = Vec::new();
        let mut skipping_local_import = false;

        for line in source.lines() {
            let trimmed = line.trim();
            if skipping_local_import {
                if trimmed.contains("./post_merge_lanes.ts") {
                    skipping_local_import = false;
                }
                continue;
            }
            if trimmed.starts_with("import ") && trimmed.contains("'node:") {
                if seen_imports.insert(trimmed.to_owned()) {
                    node_imports.push(trimmed.to_owned());
                }
                continue;
            }
            if trimmed.starts_with("import ") && trimmed.contains("./post_merge_lanes.ts") {
                continue;
            }
            if trimmed == "import {" {
                // Peek ahead via a flag: multi-line local import from `./post_merge_lanes.ts`.
                skipping_local_import = true;
                continue;
            }
            body_lines.push(line);
        }

        bodies.push(body_lines.join("\n"));
    }

    format!("{}\n\n{}\n", node_imports.join("\n"), bodies.join("\n\n"))
}

/// True when a lane executes on `main` or `train/checkpoint` so it may read and
/// write main's isolated Namespace cache volumes. Manual runs on feature
/// branches fall back to PR caches.
pub(crate) fn on_trusted_train_ref() -> Expr<Bool> {
    github().git_ref().eq("refs/heads/main").or(github()
        .git_ref()
        .eq(format!("refs/heads/{}", vars::TRAIN_CHECKPOINT_BRANCH)))
}

fn lane_dispatch() -> WorkflowDispatch {
    WorkflowDispatch::default()
        .add_input(
            "sha",
            WorkflowInput::string()
                .description(
                    "Expected commit SHA (informational; status always attaches to GITHUB_SHA)",
                )
                .default(""),
        )
        .add_input(
            "base",
            WorkflowInput::string()
                .description("Last commit this lane passed at; empty runs the full lane")
                .default(""),
        )
        .add_input(
            "mode",
            WorkflowInput::choice(["checkpoint", "feedback", "manual"])
                .description(
                    "Run mode: checkpoint (pinned ref), feedback (lookahead on main), or manual",
                )
                .default("manual"),
        )
}

fn lane_concurrency(prefix: &str) -> Concurrency {
    // Checkpoint and feedback runs serialize in separate groups so fast
    // lookahead feedback on `main` never blocks or cancels a pinned checkpoint.
    // Manual dispatches run in their own per-run group.
    let slot = input::<Str>("mode")
        .eq("checkpoint")
        .or(input::<Str>("mode").eq("feedback"))
        .then_else(input::<Str>("mode"), github().run_id());
    Concurrency::new(format!("{prefix}-{slot}")).cancel_in_progress(false)
}

/// Shared closing job for every train lane: collects JUnit XML artifacts (when
/// `download_reports` is true), posts the immutable `train/<lane>` commit
/// status on `GITHUB_SHA`, and broadcasts structured failure events on red runs.
pub(crate) fn lane_report_job(
    lane: &'static str,
    needed: Vec<String>,
    download_reports: bool,
) -> Job {
    let reports_dir = format!("{}/train-lane-reports", runner().temp());
    let mut job = Job::default()
        .name(REPORTER_JOB_NAME)
        .needs(needed)
        .cond(always().and(!cancelled()))
        .runs_on(runners::GITHUB_LINUX)
        .timeout_minutes(10u32)
        .permissions(Permissions {
            actions: Some(Level::Read),
            contents: Some(Level::Write),
            statuses: Some(Level::Write),
            ..Default::default()
        });

    if download_reports {
        job = job.add_step(
            ActionsDownloadArtifact::new("Download test reports")
                .pattern(REPORTS_PATTERN)
                .path(&reports_dir)
                .step()
                .continue_on_error(true),
        );
    }

    let mut report_step = Step::new("Post lane verdict and broadcast failures")
        .run(steps::node_script(&embed_ts(&[LANES_TS, REPORT_TS])))
        .shell("bash")
        .add_env(("GH_TOKEN", github().token()))
        .add_env(("TRAIN_LANE", lane))
        .add_env(("PINNED_SHA", input::<Str>("sha")))
        .add_env(("LANE_BASE_SHA", input::<Str>("base")))
        .add_env(("TRAIN_MODE", input::<Str>("mode")))
        .add_env(("REPORTER_JOB_NAME", REPORTER_JOB_NAME))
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
        ));

    if download_reports {
        report_step = report_step.add_env(("LANE_REPORTS_DIR", reports_dir));
    }

    job.add_step(report_step)
}

// ---------------------------------------------------------------------------
// 1. Coordinator (`train_coordinator.yml`)
// ---------------------------------------------------------------------------

pub fn train_coordinator() -> Workflow {
    Workflow::new(COORDINATOR_NAME)
        .permissions(Permissions::default())
        .on(Event::default()
            .push(Push::default().add_branch("main"))
            .workflow_run(
                WorkflowRun::default()
                    .workflows(vec![
                        STATIC_NAME.to_owned(),
                        WEB_NAME.to_owned(),
                        RUST_NAME.to_owned(),
                        E2E_NAME.to_owned(),
                    ])
                    .add_branch("main")
                    .add_branch(vars::TRAIN_CHECKPOINT_BRANCH)
                    .add_type(WorkflowRunType::Completed),
            )
            .add_schedule(Schedule::new(RECONCILE_SCHEDULE))
            .add_schedule(Schedule::new(NIGHTLY_SWEEP_SCHEDULE))
            .workflow_dispatch(
                WorkflowDispatch::default().add_input(
                    "force_full",
                    WorkflowInput::boolean()
                        .description("Force every lane to run without carry-forward (full sweep)")
                        .default(false),
                ),
            ))
        // One coordinator reconciliation at a time; queued triggers coalesce to
        // the newest state without cancelling an in-progress ref/dispatch pass.
        .concurrency(Concurrency::new("train-coordinator").cancel_in_progress(false))
        .add_job("reconcile", reconcile_job())
}

fn reconcile_job() -> Job {
    let force_full = github()
        .event_name()
        .eq("schedule")
        .and(github().event::<Str>("schedule").eq(NIGHTLY_SWEEP_SCHEDULE))
        .or(input::<Bool>("force_full").eq(true))
        .then_else("true", "false");

    Job::default()
        .name("Reconcile post-merge train")
        .cond(
            train_enabled()
                .and(github().repository().eq(vars::RELEASES_REPOSITORY))
                .and(
                    github()
                        .git_ref()
                        .eq("refs/heads/main")
                        .or(github().event_name().eq("workflow_run")),
                ),
        )
        .runs_on(runners::GITHUB_LINUX)
        .timeout_minutes(5u32)
        .permissions(Permissions {
            actions: Some(Level::Write),
            contents: Some(Level::Write),
            statuses: Some(Level::Write),
            ..Default::default()
        })
        .add_step(
            Step::new("Reconcile checkpoint, lanes, and last-green")
                .run(steps::node_script(&embed_ts(&[LANES_TS, COORDINATOR_TS])))
                .shell("bash")
                .add_env(("GH_TOKEN", github().token()))
                .add_env(("LAST_GREEN_TOKEN", vars::LAST_GREEN_TOKEN))
                .add_env(("POST_MERGE_TRAIN_HOLD", vars::POST_MERGE_TRAIN_HOLD))
                .add_env(("TRAIN_FORCE_FULL", force_full)),
        )
}

// ---------------------------------------------------------------------------
// 2. Static Lane (`train_static.yml`)
// ---------------------------------------------------------------------------

struct StaticCall {
    id: &'static str,
    name: &'static str,
    workflow: fn() -> CallJob,
    paths: Option<&'static [RepoGlob<'static>]>,
}

const STATIC_CALLS: &[StaticCall] = &[
    StaticCall {
        id: "repository-checks",
        name: "Repository checks",
        workflow: || {
            CallCodeCheckRepository::new()
                .secret_doppler_token(vars::DOPPLER_TOKEN)
                .job()
        },
        paths: None,
    },
    StaticCall {
        id: "conventions",
        name: "Conventions",
        workflow: || CallCodeCheckConventions::new().job(),
        paths: Some(code_check_conventions::PATHS),
    },
    StaticCall {
        id: "generated-workflows",
        name: "Generated workflows",
        workflow: || CallCheckGenerated::new().job(),
        paths: Some(check_generated::PATHS),
    },
    StaticCall {
        id: "proto",
        name: "Proto",
        workflow: || CallCodeCheckProto::new().job(),
        paths: Some(code_check_proto::PATHS),
    },
    StaticCall {
        id: "cargo-deny",
        name: "cargo deny",
        workflow: || CallCargoDeny::new().job(),
        paths: Some(cargo_deny::PATHS),
    },
    StaticCall {
        id: "workspace-dependencies",
        name: "Workspace dependencies",
        workflow: || CallCargoWorkspaceDependencyCheck::new().job(),
        paths: Some(cargo_workspace_dependency_check::PATHS),
    },
    StaticCall {
        id: "node-modules-nix",
        name: "node_modules nix",
        workflow: || CallCheckNodeModulesNix::new().job(),
        paths: Some(check_node_modules_nix::PATHS),
    },
    StaticCall {
        id: "deploy-nix-sources",
        name: "Deploy nix sources",
        workflow: || CallCheckDeployNixSources::new().job(),
        paths: Some(check_deploy_nix_sources::PATHS),
    },
    StaticCall {
        id: "tauri-lockfiles",
        name: "Tauri lockfiles",
        workflow: || {
            CallCheckTauriLockfiles::new()
                .run_vendoring(STATIC_FILTER.outputs.tauri_vendoring.read())
                .job()
                // `check_tauri_lockfiles.yml` declares `pull-requests: read`
                // for its path filter, so this caller job must grant it too.
                .permissions(Permissions {
                    contents: Some(Level::Read),
                    pull_requests: Some(Level::Read),
                    ..Default::default()
                })
        },
        paths: Some(check_tauri_lockfiles::PATHS),
    },
    StaticCall {
        id: "teammate-runtime-version",
        name: "Teammate runtime version",
        workflow: || CallCheckTeammateRuntimeVersion::new().job(),
        paths: Some(check_teammate_runtime_version::PATHS),
    },
    StaticCall {
        id: "sdk",
        name: "SDK",
        workflow: || CallSdkCheck::new().job(),
        paths: Some(sdk_check::PATHS),
    },
    StaticCall {
        id: "infra",
        name: "Infra",
        workflow: || CallCodeCheckInfra::new().job(),
        paths: Some(code_check_infra::PATHS),
    },
    StaticCall {
        id: "analytics-proxy",
        name: "Analytics Proxy",
        workflow: || CallCodeCheckAnalyticsProxy::new().job(),
        paths: Some(code_check_analytics_proxy::PATHS),
    },
    StaticCall {
        id: "transcription",
        name: "Transcription agent",
        workflow: || CallCodeCheckTranscription::new().job(),
        paths: Some(code_check_transcription::PATHS),
    },
    StaticCall {
        id: "observability-aws",
        name: "Observability AWS layer",
        workflow: || CallObservabilityAws::new().job(),
        paths: Some(observability_aws::PATHS),
    },
    StaticCall {
        id: "observability-image",
        name: "Observability image",
        workflow: || CallObservabilityImage::new().job(),
        paths: Some(observability_image::PATHS),
    },
    StaticCall {
        id: "observability-cluster",
        name: "Observability cluster",
        workflow: || CallObservabilityCluster::new().job(),
        paths: Some(observability_cluster::PATHS),
    },
];

const STATIC_WEB_PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("apps/web/**"),
    xtask_paths::repo_glob!("packages/**"),
    xtask_paths::repo_glob!("services/lexical_service/**"),
    xtask_paths::repo_glob!("services/ai_editing_service/**"),
    xtask_paths::repo_glob!("services/mcp_chatgpt_service/**"),
    xtask_paths::repo_glob!("package.json"),
    xtask_paths::repo_glob!("bun.lock"),
    xtask_paths::repo_glob!("flake.nix"),
    xtask_paths::repo_glob!("flake.lock"),
    xtask_paths::repo_glob!("nix/**"),
    xtask_paths::repo_glob!("nix-support/**"),
    xtask_paths::repo_glob!(".github/actions/**"),
    xtask_paths::repo_glob!(".github/workflows/train_static.yml"),
];

const STATIC_CODEGEN_PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("crates/**"),
    xtask_paths::repo_glob!("services/**"),
    xtask_paths::repo_glob!("apps/web/src/lib/service-clients/**"),
    xtask_paths::repo_glob!("apps/web/src/lib/core/database-sql/generated/**"),
    xtask_paths::repo_glob!("apps/web/src/lib/core/pptx-engine/generated/**"),
    xtask_paths::repo_glob!("apps/web/src/features/dynamic-ui/generated/**"),
    xtask_paths::repo_glob!("packages/lexical-core/generated/**"),
    xtask_paths::repo_glob!("packages/sdk/**"),
    xtask_paths::repo_glob!("Cargo.toml"),
    xtask_paths::repo_glob!("Cargo.lock"),
    xtask_paths::repo_glob!("rust-toolchain.toml"),
    xtask_paths::repo_glob!(".github/workflows/train_static.yml"),
];

struct StaticFilterOutputs {
    web_static: JobOutput<Flag>,
    web_codegen: JobOutput<Flag>,
    tauri_vendoring: JobOutput<Flag>,
}

const STATIC_FILTER: JobHandle<StaticFilterOutputs> = JobHandle::new(
    "static-filter",
    StaticFilterOutputs {
        web_static: JobOutput::new("static-filter", "web_static"),
        web_codegen: JobOutput::new("static-filter", "web_codegen"),
        tauri_vendoring: JobOutput::new("static-filter", "tauri_vendoring"),
    },
);

const STATIC_FILTER_STEP: StepHandle<()> = StepHandle::new("filter", ());

fn static_output_name(call: &StaticCall) -> String {
    call.id.replace('-', "_")
}

fn static_filter_job() -> Job {
    let base = input::<Str>("base");
    let full = base.clone().eq("");

    let mut filters = String::new();
    let mut push_group = |name: &str, globs: &[RepoGlob<'static>]| {
        filters.push_str(name);
        filters.push_str(":\n");
        for glob in globs {
            filters.push_str(&format!("  - '{}'\n", glob.as_str()));
        }
    };
    push_group("web_static", STATIC_WEB_PATHS);
    push_group("web_codegen", STATIC_CODEGEN_PATHS);
    push_group("tauri_vendoring", check_tauri_lockfiles::VENDORING_PATHS);
    for call in STATIC_CALLS {
        if let Some(paths) = call.paths {
            push_group(&static_output_name(call), paths);
        }
    }

    let flag_out = |name: &str| {
        full.clone()
            .or(steps_context(STATIC_FILTER_STEP.id())
                .output(name)
                .is_true())
            .then_else("true", "false")
    };

    let mut job = Job::default()
        .name("Filter static checks")
        .runs_on(runners::GITHUB_LINUX)
        .timeout_minutes(5u32)
        .add_output(
            STATIC_FILTER.outputs.web_static.name(),
            flag_out("web_static"),
        )
        .add_output(
            STATIC_FILTER.outputs.web_codegen.name(),
            flag_out("web_codegen"),
        )
        .add_output(
            STATIC_FILTER.outputs.tauri_vendoring.name(),
            flag_out("tauri_vendoring"),
        )
        .add_step(
            steps::checkout_action(true, false)
                .filter("blob:none")
                .step(),
        )
        .add_step(steps::prepare_blobless_checkout())
        .add_step(
            DornyPathsFilter::new("Filter static check paths", filters)
                .base(base)
                .r#ref(github().sha())
                .step()
                .id(STATIC_FILTER_STEP.id())
                .if_condition(!full.clone()),
        );

    for call in STATIC_CALLS {
        if call.paths.is_some() {
            let out = static_output_name(call);
            job = job.add_output(out.clone(), flag_out(&out));
        }
    }
    job
}

pub fn train_static() -> Workflow {
    let rust_cache_tag = on_trusted_train_ref()
        .then_else(vars::TRAIN_STATIC_RUST_CACHE_TAG, vars::CI_CACHE_TAG)
        .to_string();
    let rust_sccache = on_trusted_train_ref()
        .then_else(vars::MAIN_TESTS_CACHE_TAG, vars::CI_SCCACHE_NAME)
        .to_string();

    let mut workflow = Workflow::new(STATIC_NAME)
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_dispatch(lane_dispatch()))
        .concurrency(lane_concurrency("train-static"))
        .map(vars::with_global_env)
        .add_job(
            code_check_cloud_storage::PATH_CHECK,
            code_check_cloud_storage::path_check_against_with_cache(
                Some(input::<Str>("base")),
                rust_cache_tag.clone(),
            ),
        )
        .add_job(
            "rust-check",
            code_check_cloud_storage::check_with_cache(&rust_cache_tag, &rust_sccache, false)
                .name("Rust Check"),
        )
        .add_job(
            "graphql-schema-compat",
            code_check_cloud_storage::graphql_schema_compat_against(Some(input::<Str>("base")))
                .name("GraphQL Schema Compat"),
        )
        .add_job(STATIC_FILTER, static_filter_job())
        .add_job(
            "web-typecheck",
            web_app_check_main::typecheck_job(true)
                .add_needs(STATIC_FILTER)
                .cond(STATIC_FILTER.outputs.web_static.read().is_set()),
        )
        .add_job(
            "web-biome",
            web_app_check_main::biome_check_against(Some(input::<Str>("base")))
                .add_needs(STATIC_FILTER)
                .cond(STATIC_FILTER.outputs.web_static.read().is_set()),
        )
        .add_job(
            "web-generated-code",
            web_app_check_main::generated_code_job(true)
                .add_needs(STATIC_FILTER)
                .cond(STATIC_FILTER.outputs.web_codegen.read().is_set()),
        );

    let mut needed = vec![
        code_check_cloud_storage::PATH_CHECK.to_string(),
        "rust-check".to_owned(),
        "graphql-schema-compat".to_owned(),
        STATIC_FILTER.to_string(),
        "web-typecheck".to_owned(),
        "web-biome".to_owned(),
        "web-generated-code".to_owned(),
    ];

    for call in STATIC_CALLS {
        let mut job = (call.workflow)().name(call.name).add_needs(STATIC_FILTER);
        if call.paths.is_some() {
            let out = static_output_name(call);
            job = job.cond(needs(STATIC_FILTER.id()).output(&out).is_true());
        }
        workflow = workflow.add_job(call.id, job);
        needed.push(call.id.to_owned());
    }

    workflow.add_job("report", lane_report_job("static", needed, false))
}

// ---------------------------------------------------------------------------
// 3. Web Unit-Test Lane (`train_web.yml`)
// ---------------------------------------------------------------------------

pub fn train_web() -> Workflow {
    let main_caches = on_trusted_train_ref().then_else("true", "false");
    let web_tests = CallWebAppTests::new()
        .base(input::<Str>("base"))
        .main_caches(main_caches)
        .units_only(true)
        .job()
        .name("Web Unit Tests");

    Workflow::new(WEB_NAME)
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_dispatch(lane_dispatch()))
        .concurrency(lane_concurrency("train-web"))
        .add_job("web-units", web_tests)
        .add_job(
            "report",
            lane_report_job("web", vec!["web-units".to_owned()], true),
        )
}

// ---------------------------------------------------------------------------
// 4. Rust Test Lane (`train_rust.yml`)
// ---------------------------------------------------------------------------

pub fn train_rust() -> Workflow {
    let main_caches = on_trusted_train_ref().then_else("true", "false");
    let rust_tests = CallCloudStorageTests::new()
        .base(input::<Str>("base"))
        .main_caches(main_caches)
        .job()
        .name("Rust Tests");

    Workflow::new(RUST_NAME)
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_dispatch(lane_dispatch()))
        .concurrency(lane_concurrency("train-rust"))
        .add_job("rust-tests", rust_tests)
        .add_job(
            "report",
            lane_report_job("rust", vec!["rust-tests".to_owned()], true),
        )
}

// ---------------------------------------------------------------------------
// 5. E2E / Browser Lane (`train_e2e.yml`)
// ---------------------------------------------------------------------------

pub fn train_e2e() -> Workflow {
    let main_caches = on_trusted_train_ref().then_else("true", "false");
    let e2e_tests = CallWebAppTests::new()
        .base(input::<Str>("base"))
        .main_caches(main_caches)
        .e2e_only(true)
        .job()
        .name("Browser & Functional E2E");

    Workflow::new(E2E_NAME)
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_dispatch(lane_dispatch()))
        .concurrency(lane_concurrency("train-e2e"))
        .add_job("e2e-tests", e2e_tests)
        .add_job(
            "report",
            lane_report_job("e2e", vec!["e2e-tests".to_owned()], true),
        )
}
