//! `PR CI` — the pull request checks, run when someone adds the [`RUN_LABEL`]
//! label instead of on every push. Generated into `pr-ci.yml`.
//!
//! `start` removes the label, so adding it again runs CI again, and checks that
//! the merge commit GitHub built holds the PR head. The check workflows run as
//! reusable workflows; the path-filtered ones only when their files changed.
//! `CI gate` then sets the [`GATE_CONTEXT`] commit status on the PR head, which
//! `main` requires: a new push has no status until CI runs on it.
//!
//! The gate waits for every job, so every job sets `timeout-minutes`; GitHub's
//! default is six hours. A job's limit is the larger of twice its p99 run time
//! and 1.2 times its slowest run that no platform stall slowed, from the CI
//! telemetry in Loki (`infra/stacks/observability/README.md`), rounded up to 5
//! minutes. It is at least 10, or 15 for a job that sets up Nix (a cold setup
//! takes up to 9), and at least 5 more than any step limit inside it, such as
//! [`DEV_SHELL_TIMEOUT_MINUTES`](crate::workflows::vars::DEV_SHELL_TIMEOUT_MINUTES).
//! Status checks that only read other jobs' results get 5. A called job that
//! times out ends cancelled, which cancels its call and fails the gate.
//!
//! Every label fires `labeled`, so runs for any other label skip every job and
//! take a concurrency group of their own: they can't cancel a requested run or
//! post a result. Fork PRs get a read-only token, so `ci_gate_fork` removes
//! their label and sets their status.

use gh_workflow::expr::typed::{
    Bool, Expr, JobHandle, StepHandle, Str, cancelled, github, needs, steps, to_json, whole_needs,
};
use gh_workflow::{
    CallJob, Concurrency, Event, Job, Level, Permissions, PullRequest, PullRequestType, Run, Step,
    Use, Workflow,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::{
    CallCargoDeny, CallCargoWorkspaceDependencyCheck, CallCheckDeployNixSources,
    CallCheckGenerated, CallCheckNodeModulesNix, CallCheckTauriLockfiles,
    CallCheckTeammateRuntimeVersion, CallCodeCheckAnalyticsProxy, CallCodeCheckCloudStorage,
    CallCodeCheckConventions, CallCodeCheckInfra, CallCodeCheckTranscription, CallDesktopCheck,
    CallDesktopWindows, CallObservabilityAws, CallObservabilityCluster, CallObservabilityImage,
    CallSdkCheck, CallTestMacrodUpdate, CallWebAppCheckMain, DornyPathsFilter,
};
use crate::workflows::{
    cargo_deny, cargo_workspace_dependency_check, check_deploy_nix_sources, check_generated,
    check_node_modules_nix, check_tauri_lockfiles, check_teammate_runtime_version,
    code_check_analytics_proxy, code_check_conventions, code_check_infra, code_check_transcription,
    desktop_check, desktop_windows, observability_aws, observability_cluster, observability_image,
    runners, sdk_check, steps, test_macrod_update,
};

#[cfg(test)]
mod test;

/// Adding this label to a PR runs CI on its head.
pub const RUN_LABEL: &str = "run-ci";

/// The commit status `main`'s ruleset requires.
pub const GATE_CONTEXT: &str = "CI gate";

/// Where the status links before CI has run: how to run it and wait on it.
pub const GATE_DOCS_URL: &str =
    "https://github.com/macro-inc/macro/blob/main/.agents/skills/run-ci/SKILL.md";

fn requested() -> Expr<Bool> {
    github().event::<Str>("label.name").eq(RUN_LABEL)
}

fn pr_number() -> Expr<Str> {
    github().event("pull_request.number")
}

/// Job names the fork step reads back from a finished run (`ci_gate.ts`).
pub const START_JOB: &str = "Start";
pub const GATE_JOB: &str = "CI gate";

/// Takes the request and path-filters the calls; its outputs are one flag
/// per path-filtered call, named by [`output_name`] at run time.
const START: JobHandle<()> = JobHandle::new("start", ());
/// The path filter in [`START`]; one output per path-filtered call without
/// [`Call::ignored`] files.
const FILTER: StepHandle<()> = StepHandle::new("filter", ());
/// The path filter in [`START`] for the calls with [`Call::ignored`] files;
/// one output per path of theirs, named by [`ignoring_output_name`].
const FILTER_IGNORING: StepHandle<()> = StepHandle::new("filter-ignoring", ());

/// A check workflow `PR CI` calls.
struct Call {
    id: &'static str,
    /// Prefixes the called jobs' check names: `Web App / Typecheck`.
    name: &'static str,
    /// A job calling the workflow; [`call_job`] names it and passes secrets.
    workflow: fn() -> CallJob,
    /// Files that make it run; `None` runs it on every request.
    paths: Option<&'static [RepoGlob<'static>]>,
    /// Files that never make it run, even under one of its `paths`: a PR
    /// that changes only these skips it.
    ignored: &'static [RepoGlob<'static>],
    /// Whether `CI gate` waits for it. A call outside the gate still runs and
    /// shows its checks on the PR, but cannot block merging.
    gating: bool,
}

const CALLS: &[Call] = &[
    Call {
        id: "cloud-storage",
        name: "Cloud Storage",
        workflow: || CallCodeCheckCloudStorage::new().job().inherit_secrets(),
        paths: None,
        ignored: &[],
        gating: true,
    },
    Call {
        id: "web-app",
        name: "Web App",
        workflow: || CallWebAppCheckMain::new().job().inherit_secrets(),
        paths: None,
        ignored: &[],
        gating: true,
    },
    Call {
        id: "analytics-proxy",
        name: "Analytics Proxy",
        workflow: || CallCodeCheckAnalyticsProxy::new().job(),
        paths: Some(code_check_analytics_proxy::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "transcription",
        name: "Transcription agent",
        workflow: || CallCodeCheckTranscription::new().job(),
        paths: Some(code_check_transcription::PATHS),
        gating: true,
    },
    Call {
        id: "infra",
        name: "Infra",
        workflow: || CallCodeCheckInfra::new().job().inherit_secrets(),
        paths: Some(code_check_infra::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "conventions",
        name: "Conventions",
        workflow: || CallCodeCheckConventions::new().job().inherit_secrets(),
        paths: Some(code_check_conventions::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "cargo-deny",
        name: "cargo deny",
        workflow: || CallCargoDeny::new().job().inherit_secrets(),
        paths: Some(cargo_deny::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "workspace-dependencies",
        name: "Workspace dependencies",
        workflow: || {
            CallCargoWorkspaceDependencyCheck::new()
                .job()
                .inherit_secrets()
        },
        paths: Some(cargo_workspace_dependency_check::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "generated-workflows",
        name: "Generated workflows",
        workflow: || CallCheckGenerated::new().job().inherit_secrets(),
        paths: Some(check_generated::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "node-modules-nix",
        name: "node_modules nix",
        workflow: || CallCheckNodeModulesNix::new().job().inherit_secrets(),
        paths: Some(check_node_modules_nix::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "deploy-nix-sources",
        name: "Deploy nix sources",
        workflow: || CallCheckDeployNixSources::new().job().inherit_secrets(),
        paths: Some(check_deploy_nix_sources::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "tauri-lockfiles",
        name: "Tauri lockfiles",
        workflow: || CallCheckTauriLockfiles::new().job().inherit_secrets(),
        paths: Some(check_tauri_lockfiles::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "teammate-runtime-version",
        name: "Teammate runtime version",
        workflow: || CallCheckTeammateRuntimeVersion::new().job(),
        paths: Some(check_teammate_runtime_version::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "desktop",
        name: "Desktop app",
        workflow: || CallDesktopCheck::new().job().inherit_secrets(),
        paths: Some(desktop_check::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "sdk",
        name: "SDK",
        workflow: || CallSdkCheck::new().job().inherit_secrets(),
        paths: Some(sdk_check::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "observability-aws",
        name: "Observability AWS layer",
        workflow: || CallObservabilityAws::new().job().inherit_secrets(),
        paths: Some(observability_aws::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "observability-image",
        name: "Observability image",
        workflow: || CallObservabilityImage::new().job().inherit_secrets(),
        paths: Some(observability_image::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "observability-cluster",
        name: "Observability cluster",
        workflow: || CallObservabilityCluster::new().job().inherit_secrets(),
        paths: Some(observability_cluster::PATHS),
        ignored: &[],
        gating: true,
    },
    Call {
        id: "macrod-update",
        name: "macrod update",
        workflow: || CallTestMacrodUpdate::new().job().inherit_secrets(),
        paths: Some(test_macrod_update::PATHS),
        ignored: &[],
        gating: true,
    },
    // Outside the gate until the Windows runner has a track record: a cold
    // build takes most of an hour.
    Call {
        id: "desktop-windows",
        name: "Desktop Windows",
        workflow: || CallDesktopWindows::new().job().inherit_secrets(),
        paths: Some(desktop_windows::PATHS),
        ignored: desktop_windows::IGNORED,
        gating: false,
    },
];

/// Build the workflow.
pub fn pr_ci() -> Workflow {
    let workflow = Workflow::new("PR CI")
        .on(Event::default().pull_request(
            PullRequest::default()
                .add_branch("main")
                .add_type(PullRequestType::Labeled),
        ))
        .concurrency(
            // One group per PR for requests, so a newer request cancels the
            // older run; a group per run for every other label.
            Concurrency::new(format!(
                "pr-ci-{}-{}",
                pr_number(),
                requested().then_else("requested", github().run_id())
            ))
            .cancel_in_progress(true),
        )
        .add_job(START, start());

    CALLS
        .iter()
        .fold(workflow, |workflow, call| {
            workflow.add_job(call.id, call_job(call))
        })
        .add_job("gate", gate())
}

/// The output that says whether a path-filtered call runs.
fn output_name(call: &Call) -> String {
    call.id.replace('-', "_")
}

/// A step running `scripts/ci_gate.ts` in one of its modes.
pub(crate) fn gate_step(name: &str, mode: &str) -> Step<Run> {
    Step::new(name)
        .run(steps::node_script(include_str!("scripts/ci_gate.ts")))
        .shell("bash")
        .add_env(("CI_GATE_MODE", mode))
        .add_env(("CI_GATE_CONTEXT", GATE_CONTEXT))
        .add_env(("CI_GATE_LABEL", RUN_LABEL))
        .add_env(("GH_TOKEN", github().token()))
}

/// The PR facts the start and gate steps act on.
fn with_pull_request(step: Step<Run>) -> Step<Run> {
    step.add_env(("PR_NUMBER", pr_number()))
        .add_env(("HEAD_SHA", github().event::<Str>("pull_request.head.sha")))
        .add_env((
            "SAME_REPO",
            github()
                .event::<Str>("pull_request.head.repo.full_name")
                .eq(github().repository()),
        ))
        .add_env((
            "RUN_URL",
            format!(
                "{}/{}/actions/runs/{}",
                github().server_url(),
                github().repository(),
                github().run_id()
            ),
        ))
}

fn start() -> Job {
    let job = Job::default()
        .name(START_JOB)
        .cond(requested())
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .timeout_minutes(5u32)
        .permissions(Permissions {
            contents: Some(Level::Read),
            issues: Some(Level::Write),
            pull_requests: Some(Level::Write),
            statuses: Some(Level::Write),
            ..Default::default()
        })
        .add_step(
            with_pull_request(gate_step("Take the request", "start"))
                .add_env(("MERGE_SHA", github().sha())),
        )
        .add_step(paths_filter());
    let job = if CALLS.iter().any(|call| !call.ignored.is_empty()) {
        job.add_step(paths_filter_ignoring())
    } else {
        job
    };

    CALLS
        .iter()
        .filter_map(|call| call.paths.map(|paths| (call, paths)))
        .fold(job, |job, (call, paths)| {
            let output = output_name(call);
            let matched = if call.ignored.is_empty() {
                steps(FILTER.id()).output(&output).to_string()
            } else {
                // `'true'` when a changed file outside the ignored ones
                // matches any of the call's paths.
                (0..paths.len())
                    .map(|index| {
                        steps(FILTER_IGNORING.id())
                            .output(&ignoring_output_name(call, index))
                            .is_true()
                    })
                    .reduce(Expr::or)
                    .expect("a path-filtered call has paths")
                    .to_string()
            };
            job.add_output(output, matched)
        })
}

/// One filter per path-filtered call without ignored files, from the same
/// list its push trigger uses. The PR's files come from the API, so no
/// checkout.
fn paths_filter() -> Step<Use> {
    let filters: String = CALLS
        .iter()
        .filter(|call| call.ignored.is_empty())
        .filter_map(|call| call.paths.map(|paths| (output_name(call), paths)))
        .map(|(output, paths)| {
            let globs: String = paths
                .iter()
                .map(|path| format!("  - '{}'\n", path.as_str()))
                .collect();
            format!("{output}:\n{globs}")
        })
        .collect();

    DornyPathsFilter::new("Filter changed paths", filters)
        .step()
        .id(FILTER.id())
}

/// The filter output for one path of a call with ignored files.
fn ignoring_output_name(call: &Call, index: usize) -> String {
    format!("{}__{index}", output_name(call))
}

/// The calls with ignored files. A file matches a filter of `paths-filter`
/// when any of its patterns does, so a `!` pattern there would match every
/// other file; with `predicate-quantifier: every` it must match all of them,
/// so each of a call's paths gets a filter of its own, holding that path and
/// the exclusions, and [`start`] ORs them.
fn paths_filter_ignoring() -> Step<Use> {
    let filters: String = CALLS
        .iter()
        .filter(|call| !call.ignored.is_empty())
        .filter_map(|call| call.paths.map(|paths| (call, paths)))
        .flat_map(|(call, paths)| {
            paths.iter().enumerate().map(move |(index, path)| {
                let excluded: String = call
                    .ignored
                    .iter()
                    .map(|ignored| format!("  - '!{}'\n", ignored.as_str()))
                    .collect();
                format!(
                    "{}:\n  - '{}'\n{excluded}",
                    ignoring_output_name(call, index),
                    path.as_str()
                )
            })
        })
        .collect();

    DornyPathsFilter::new("Filter changed paths, ignoring some files", filters)
        .predicate_quantifier("every")
        .step()
        .id(FILTER_IGNORING.id())
}

fn call_job(call: &Call) -> CallJob {
    let job = (call.workflow)().name(call.name).add_needs(START);

    match call.paths {
        Some(_) => job.cond(needs(START.id()).output(&output_name(call)).is_true()),
        None => job,
    }
}

/// Runs unless the run was cancelled (a newer request superseded it) or was
/// never a request. A skipped call is a path filter that didn't match.
fn gate() -> Job {
    let needed = std::iter::once(START.id())
        .chain(CALLS.iter().filter(|call| call.gating).map(|call| call.id))
        .map(str::to_string)
        .collect::<Vec<_>>();

    Job::default()
        .name(GATE_JOB)
        .needs(needed)
        .cond((!cancelled()).and(START.result().ne("skipped")))
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .timeout_minutes(5u32)
        .permissions(Permissions {
            statuses: Some(Level::Write),
            ..Default::default()
        })
        .add_step(
            with_pull_request(gate_step("Set the CI gate status", "finish"))
                .add_env(("NEEDS", to_json(whole_needs()))),
        )
}
