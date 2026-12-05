//! `Main Tests` — the test suites that used to run on every pull request: the
//! web app's Vitest shards, functional and browser suites ([`web_app_tests`])
//! and the workspace's nextest suite ([`cloud_storage_tests`]). Generated
//! into `main_tests.yml`.
//!
//! Pull requests keep the static, verification and codegen checks (`PR CI`);
//! agents and people run the tests their change affects while they work. This
//! workflow runs after a push to `main` that changes what the suites test,
//! one run at a time with only the newest push waiting
//! ([`email_e2e::concurrency`]), so a burst of merges is tested together. It
//! tests the changes since `main` last passed ([`BASE`]), so a push the path
//! filter skipped or the queue replaced is tested by the next run. The
//! nightly sweep and a run by hand test everything.
//!
//! Its last job tells Macro Alerts when the pushes or the sweep turn red, with
//! the last passing commit, the commits since with their pull requests and
//! authors, and the jobs and tests that failed, and when they pass again
//! ([`email_e2e_alert`]). On a turn to red, [`GUARD`] starts `Main Guard`
//! ([`main_guard`](super::main_guard)), which bisects to the culprit and opens
//! a pull request that reverts or fixes it; see `docs/development/ci.md`.

use gh_workflow::expr::typed::{
    JobHandle, JobOutput, StepHandle, StepOutput, Str, cancelled, github,
};
use gh_workflow::{
    Event, Job, Level, Permissions, Push, Schedule, Step, Workflow, WorkflowDispatch,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::{CallCloudStorageTests, CallWebAppTests};
use crate::workflows::{email_e2e, email_e2e_alert, main_guard, runners};

#[cfg(test)]
mod test;

/// The generated file, which the base job looks up its passing runs by.
const FILE: &str = "main_tests.yml";

/// Files whose change on `main` starts a run: a superset of both suites'
/// path filters, which then decide what runs.
pub(crate) const MAIN_PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("apps/**"),
    xtask_paths::repo_glob!("packages/**"),
    xtask_paths::repo_glob!("crates/**"),
    xtask_paths::repo_glob!("services/**"),
    xtask_paths::repo_glob!("tooling/**"),
    xtask_paths::repo_glob!("static_assets/**"),
    xtask_paths::repo_glob!("nix/**"),
    xtask_paths::repo_glob!("nix-support/**"),
    xtask_paths::repo_glob!(".cargo/**"),
    xtask_paths::repo_glob!(".config/**"),
    xtask_paths::repo_glob!(".sqlx/**"),
    xtask_paths::repo_glob!(".github/actions/**"),
    // How the suites run: a change to them alone still runs them.
    xtask_paths::repo_glob!(".github/workflows/main_tests.yml"),
    xtask_paths::repo_glob!(".github/workflows/web-app-tests.yml"),
    xtask_paths::repo_glob!(".github/workflows/cloud_storage_tests.yml"),
    xtask_paths::repo_glob!(".github/services-config.json"),
    xtask_paths::repo_glob!("Cargo.toml"),
    xtask_paths::repo_glob!("Cargo.lock"),
    xtask_paths::repo_glob!("Cross.toml"),
    xtask_paths::repo_glob!("clippy.toml"),
    xtask_paths::repo_glob!("deny.toml"),
    xtask_paths::repo_glob!("rust-toolchain.toml"),
    xtask_paths::repo_glob!("flake.nix"),
    xtask_paths::repo_glob!("flake.lock"),
    xtask_paths::repo_glob!("package.json"),
    xtask_paths::repo_glob!("bun.lock"),
];

/// 03:00 UTC, an hour before the end-to-end sweeps.
const NIGHTLY: &str = "0 3 * * *";

/// The artifacts the test jobs upload their JUnit reports as.
const REPORTS: &str = "main-tests-report-*";

/// What a failure links to.
const WHAT_TO_DO: &str = "docs/development/ci.md#when-main-tests-fail";

pub(crate) struct BaseOutputs {
    /// The commit `main` last passed at, or empty to test everything.
    pub(crate) sha: JobOutput<Str>,
    /// The newest commit `main` passed at that this one descends from, for
    /// every event; empty when there is none. The alert and the main guard
    /// read the range from it.
    pub(crate) last_green: JobOutput<Str>,
    /// `true` only when the run is of `main` itself, compared case-sensitively
    /// ([`crate::workflows::vars::MAIN_CACHES_INPUT`]).
    pub(crate) main_caches: JobOutput<Str>,
}

/// The job that finds the commit to test the changes since.
pub(crate) const BASE: JobHandle<BaseOutputs> = JobHandle::new(
    "base",
    BaseOutputs {
        sha: JobOutput::new("base", "sha"),
        last_green: JobOutput::new("base", "last_green"),
        main_caches: JobOutput::new("base", "main_caches"),
    },
);

struct FindOutputs {
    sha: StepOutput<Str>,
    last_green: StepOutput<Str>,
    main_caches: StepOutput<Str>,
}

const FIND: StepHandle<FindOutputs> = StepHandle::new(
    "find",
    FindOutputs {
        sha: StepOutput::new("find", "sha"),
        last_green: StepOutput::new("find", "last_green"),
        main_caches: StepOutput::new("find", "main_caches"),
    },
);

/// The call of [`web_app_tests`].
pub(crate) const WEB: JobHandle<()> = JobHandle::new("web-app", ());
/// The call of [`cloud_storage_tests`].
pub(crate) const CLOUD: JobHandle<()> = JobHandle::new("cloud-storage", ());

/// Build the workflow.
pub fn main_tests() -> Workflow {
    let push = MAIN_PATHS
        .iter()
        .fold(Push::default().add_branch("main"), |push, path| {
            push.add_path(path.as_str())
        });
    Workflow::new("Main Tests")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .push(push)
            .add_schedule(Schedule::new(NIGHTLY))
            .workflow_dispatch(WorkflowDispatch::default()))
        .concurrency(email_e2e::concurrency("main-tests"))
        .add_job(BASE, base())
        .add_job(
            WEB,
            CallWebAppTests::new()
                .base(BASE.outputs.sha.read())
                .main_caches(BASE.outputs.main_caches.read())
                .job()
                .name("Web App")
                .add_needs(BASE),
        )
        .add_job(
            CLOUD,
            CallCloudStorageTests::new()
                .base(BASE.outputs.sha.read())
                .main_caches(BASE.outputs.main_caches.read())
                .job()
                .name("Cloud Storage")
                .add_needs(BASE),
        )
        .add_job(
            email_e2e_alert::TURN,
            email_e2e_alert::with_turn_outputs(email_e2e_alert::job_reading(
                &[BASE.to_string(), WEB.to_string(), CLOUD.to_string()],
                REPORTS,
                WHAT_TO_DO,
                BASE.outputs.last_green.read(),
            )),
        )
        .add_job(GUARD, guard())
}

/// The job that starts [`main_guard`](super::main_guard).
pub(crate) const GUARD: JobHandle<()> = JobHandle::new("guard", ());

/// On a turn from green to red, starts `Main Guard` on the red commit, the
/// last green one and this run. A dispatch runs the workflow file on `main`,
/// so it only works once `main_guard.yml` is there.
fn guard() -> Job {
    // `!cancelled()`, not the implicit `success()`, which also needs every
    // job before the alert to have passed, and on a turn to red one has not.
    let turned = (!cancelled()).and(
        email_e2e_alert::TURN
            .outputs
            .turned_red
            .read()
            .is_set()
            .and(email_e2e_alert::TURN.outputs.last_green.read().ne("")),
    );
    Job::default()
        .name("Start the main guard")
        .add_needs(email_e2e_alert::TURN)
        .cond(turned)
        .timeout_minutes(5u32)
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .permissions(Permissions {
            actions: Some(Level::Write),
            ..Default::default()
        })
        .add_step(
            Step::new("Dispatch Main Guard")
                .run(format!(
                    r#"gh workflow run {} --repo "$GITHUB_REPOSITORY" --ref main -f {}="$RED" -f {}="$GREEN" -f {}="$RUN""#,
                    main_guard::FILE,
                    main_guard::RED_INPUT,
                    main_guard::GREEN_INPUT,
                    main_guard::RUN_INPUT,
                ))
                .shell("bash")
                .add_env(("GH_TOKEN", github().token()))
                .add_env(("RED", github().sha()))
                .add_env(("GREEN", email_e2e_alert::TURN.outputs.last_green.read()))
                .add_env(("RUN", github().run_id())),
        )
}

/// Finds the commit `main` last passed at (`scripts/main_tests_base.sh`).
fn base() -> Job {
    Job::default()
        .name("Find the last pass")
        .timeout_minutes(5u32)
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .permissions(Permissions {
            actions: Some(Level::Read),
            contents: Some(Level::Read),
            ..Default::default()
        })
        .add_output(BASE.outputs.sha.name(), FIND.outputs.sha.read())
        .add_output(
            BASE.outputs.last_green.name(),
            FIND.outputs.last_green.read(),
        )
        .add_output(
            BASE.outputs.main_caches.name(),
            FIND.outputs.main_caches.read(),
        )
        .add_step(
            Step::new("Find the commit main last passed at")
                .run(include_str!("scripts/main_tests_base.sh"))
                .id(FIND.id())
                .shell("bash")
                .add_env(("GH_TOKEN", github().token()))
                .add_env(("EVENT", github().event_name()))
                .add_env(("WORKFLOW_FILE", FILE)),
        )
}
