//! `Main Guard` — what runs when [`main_tests`](super::main_tests) turns `main`
//! red: it finds the commit that broke the tests and proposes the way back as
//! a pull request. Generated into `main_guard.yml`.
//!
//! `Main Tests`' last job dispatches it on a turn from green to red, with the
//! red commit, the last green one and the red run. It does not run on a push
//! or a pull request, and a run by hand takes the same three inputs.
//!
//! ```text
//! triage ──► web guard ───┐
//!        └─► cloud guard ─┴─► report: push the branch, open the pull
//!                             request, tell Macro Alerts
//! ```
//!
//! - [`TRIAGE`] reads the red run's JUnit reports and starts a guard job only
//!   for a suite whose report names a failed test.
//! - Each guard job sets the suite up and runs `scripts/main_guard.ts`: the
//!   failing tests twice at the red commit (a pass is a flake: nothing is
//!   reverted), then `git bisect` over the first-parent commits since the last
//!   green one, running only those tests. A culprit that changes a migration,
//!   infrastructure or a workflow is never reverted; its author fixes forward.
//!   Otherwise an optional agent ([`vars::MAIN_GUARD_AGENT`]) gets a bounded
//!   attempt at a fix forward that may not touch a test, and without one the
//!   culprit is reverted. The guard jobs hold no token that can write.
//! - [`REPORT`] runs no code from the repository: it applies the guard's
//!   commit to `main`, pushes the branch and opens a pull request with
//!   [`vars::MAIN_GUARD_TOKEN`], labelled `run-ci`, then tells Macro Alerts.
//!   Review and branch protection still decide whether it merges; nothing here
//!   merges or pushes to `main`.
//!
//! The guard jobs mount no volume pull request jobs write: their runner has a
//! cache tag of its own, and they set Nix up without the pull request seed.

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, StepHandle, StepOutput, Str, always, github, input,
};
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Run, Step, Use, Workflow, WorkflowDispatch,
    WorkflowInput, ZizmorRule,
};
use xtask_paths::RuntimePath;

use crate::workflows::actions::ActionsDownloadArtifact;
use crate::workflows::code_check_cloud_storage::{
    DATE_LIVE_QUERY_CRATES, configure_postgres, postgres_service, redis_service,
    with_test_compile_env,
};
use crate::workflows::steps::FluentBuilder;
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// The generated file, which `Main Tests` dispatches.
pub(crate) const FILE: &str = "main_guard.yml";

/// The inputs, which `Main Tests` sets.
pub(crate) const RED_INPUT: &str = "red_sha";
pub(crate) const GREEN_INPUT: &str = "green_sha";
pub(crate) const RUN_INPUT: &str = "run_id";

/// The cache tag of the guard jobs' runners: a volume only they write.
const CACHE_TAG: &str = "main-guard";

/// Who the guard's commits are by.
const BOT_NAME: &str = "main-guard";
const BOT_EMAIL: &str = "main-guard@users.noreply.github.com";

pub(crate) struct TriageOutputs {
    /// Whether a web report names a failed test.
    pub(crate) web: JobOutput<Flag>,
    /// Whether the workspace report names a failed test.
    pub(crate) cloud: JobOutput<Flag>,
}

/// The job that picks the suites to bisect.
pub(crate) const TRIAGE: JobHandle<TriageOutputs> = JobHandle::new(
    "triage",
    TriageOutputs {
        web: JobOutput::new("triage", "web"),
        cloud: JobOutput::new("triage", "cloud"),
    },
);

struct ReadOutputs {
    web: StepOutput<Flag>,
    cloud: StepOutput<Flag>,
}

const READ: StepHandle<ReadOutputs> = StepHandle::new(
    "read",
    ReadOutputs {
        web: StepOutput::new("read", "web"),
        cloud: StepOutput::new("read", "cloud"),
    },
);

/// The guard job of each suite.
pub(crate) const WEB: JobHandle<()> = JobHandle::new("web", ());
pub(crate) const CLOUD: JobHandle<()> = JobHandle::new("cloud", ());

/// The job that opens the pull requests and tells Macro Alerts.
pub(crate) const REPORT: JobHandle<()> = JobHandle::new("report", ());

/// A suite the guard bisects.
struct Suite {
    /// `MAIN_GUARD_SUITE`.
    id: &'static str,
    /// The red run's report artifacts of the suite.
    reports: &'static str,
    /// What each commit needs before its tests run.
    prepare: String,
}

fn web_suite() -> Suite {
    Suite {
        id: "web",
        reports: "main-tests-report-web-*",
        // What `setup-reqs-web` does, at each commit.
        prepare: indoc::indoc! {"
            printf '[run]\\nbun = true\\n' >> bunfig.toml
            bun install --frozen-lockfile
            cd apps/web
            just build-agent-fold-wasm
            just build-natural-time-wasm"}
        .to_string(),
    }
}

fn cloud_suite() -> Suite {
    Suite {
        id: "cloud",
        reports: "main-tests-report-cloud-storage",
        prepare: format!(
            "just setup_test_envs\n{DATE_LIVE_QUERY_CRATES}\njust initialize_dbs\njust setup_test_template"
        ),
    }
}

/// Build the workflow.
pub fn main_guard() -> Workflow {
    let dispatch = [
        (RED_INPUT, "The commit Main Tests failed at"),
        (GREEN_INPUT, "The commit Main Tests last passed at"),
        (RUN_INPUT, "The id of the run that failed"),
    ]
    .into_iter()
    .fold(WorkflowDispatch::default(), |dispatch, (name, about)| {
        dispatch.add_input(
            name,
            WorkflowInput::string().description(about).required(true),
        )
    });
    Workflow::new("Main Guard")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_dispatch(dispatch))
        .concurrency(Concurrency::new("main-guard").cancel_in_progress(false))
        .add_job(TRIAGE, triage())
        .add_job(WEB, guard(&web_suite(), TRIAGE.outputs.web.read().is_set()))
        .add_job(
            CLOUD,
            guard(&cloud_suite(), TRIAGE.outputs.cloud.read().is_set()),
        )
        .add_job(REPORT, report())
}

/// The red run's reports matching `pattern`, each in a directory of its own.
fn download_reports(pattern: &str) -> Step<Use> {
    ActionsDownloadArtifact::new("Download the red run's test reports")
        .pattern(pattern)
        .path(reports_dir())
        .run_id(input::<Str>(RUN_INPUT))
        .github_token(github().token())
        .step()
}

/// Where the red run's reports are downloaded to.
const REPORTS_DIR: RuntimePath<'static> = xtask_paths::runtime_path!("/tmp/main-guard-reports");

fn reports_dir() -> &'static str {
    REPORTS_DIR.as_str()
}

fn reads_runs() -> Permissions {
    Permissions {
        actions: Some(Level::Read),
        contents: Some(Level::Read),
        ..Default::default()
    }
}

fn triage() -> Job {
    Job::default()
        .name("Find the suites to bisect")
        .timeout_minutes(5u32)
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .permissions(reads_runs())
        .add_output(TRIAGE.outputs.web.name(), READ.outputs.web.read())
        .add_output(TRIAGE.outputs.cloud.name(), READ.outputs.cloud.read())
        .add_step(download_reports("main-tests-report-*"))
        .add_step(
            Step::new("Read the reports")
                .run(steps::node_script_calling(
                    include_str!("scripts/main_guard.ts"),
                    "triageStep",
                ))
                .id(READ.id())
                .shell("bash")
                .add_env(("MAIN_GUARD_REPORTS", reports_dir())),
        )
}

/// Where a guard job leaves what it found, for [`REPORT`].
const OUT_DIR: RuntimePath<'static> = xtask_paths::runtime_path!("/tmp/main-guard");

fn out_dir() -> &'static str {
    OUT_DIR.as_str()
}

/// The guard job of `suite`, which runs when `wanted`.
fn guard(suite: &Suite, wanted: Expr<Bool>) -> Job {
    let job = Job::default()
        .name(format!("Bisect the {} suite", suite.id))
        .add_needs(TRIAGE)
        .cond(wanted)
        .timeout_minutes(150u32)
        .permissions(reads_runs())
        .add_env(("CI", "true"));
    let job = match suite.id {
        "web" => job
            .runs_on(runners::Runner::Mid.with_cache_tag(CACHE_TAG))
            .add_step(checkout())
            .add_step(steps::mount_web_cache_volume(false))
            .add_step(steps::setup_nix())
            .add_step(steps::setup_reqs_web("Setup", false)),
        _ => job
            .runs_on(runners::Runner::Large.with_cache_tag(CACHE_TAG))
            .add_env(("REDIS_URI", "redis://127.0.0.1:6379"))
            .add_env(("NEXTEST_TEST_THREADS", vars::NEXTEST_TEST_THREADS))
            .map(with_test_compile_env)
            .add_env(("SCCACHE_IDLE_TIMEOUT", "0"))
            .add_service("postgres", postgres_service())
            .add_service("redis", redis_service())
            .add_step(checkout())
            .add_step(steps::mount_cache_volume())
            .add_step(steps::setup_nix())
            .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
            .add_step(steps::configure_namespace_sccache(vars::CI_SCCACHE_NAME))
            .add_step(steps::start_sccache_server())
            .add_step(steps::code_mode_assets())
            .add_step(configure_postgres()),
    };
    job.add_step(download_reports(suite.reports))
        .add_step(run_guard(suite))
        .add_step(
            steps::upload_artifact(&format!("main-guard-{}", suite.id), OUT_DIR)
                .add_with(("if-no-files-found", "ignore"))
                .add_with(("retention-days", 14))
                .if_condition(always()),
        )
}

/// `main` with its history, so bisect can walk it and reverts start from
/// `origin/main`. No credentials are kept.
fn checkout() -> Step<Use> {
    steps::checkout_action(true, false).r#ref("main").step()
}

fn run_guard(suite: &Suite) -> Step<Run> {
    Step::new("Find the culprit")
        .run(steps::node_script(include_str!("scripts/main_guard.ts")))
        .shell("bash")
        // Reads the culprit's author; the tests never see it.
        .add_env(("GH_TOKEN", github().token()))
        .add_env(("MAIN_GUARD_SUITE", suite.id))
        .add_env(("MAIN_GUARD_REPORTS", reports_dir()))
        .add_env(("MAIN_GUARD_OUT", format!("{}/{}", out_dir(), suite.id)))
        .add_env(("MAIN_GUARD_RED", input::<Str>(RED_INPUT)))
        .add_env(("MAIN_GUARD_GREEN", input::<Str>(GREEN_INPUT)))
        .add_env(("MAIN_GUARD_PREPARE", suite.prepare.as_str()))
        .add_env(("MAIN_GUARD_RUN_URL", red_run_url()))
        .add_env(("MAIN_GUARD_AGENT", vars::MAIN_GUARD_AGENT))
        .add_env(("MAIN_GUARD_AGENT_MINUTES", "20"))
        .add_env(("MAIN_GUARD_AGENT_KEY", vars::MAIN_GUARD_AGENT_KEY))
        .add_env(("GIT_AUTHOR_NAME", BOT_NAME))
        .add_env(("GIT_AUTHOR_EMAIL", BOT_EMAIL))
        .add_env(("GIT_COMMITTER_NAME", BOT_NAME))
        .add_env(("GIT_COMMITTER_EMAIL", BOT_EMAIL))
}

/// The red run.
fn red_run_url() -> String {
    format!(
        "{}/{}/actions/runs/{}",
        github().server_url(),
        github().repository(),
        input::<Str>(RUN_INPUT)
    )
}

/// This run.
fn run_url() -> String {
    format!(
        "{}/{}/actions/runs/{}",
        github().server_url(),
        github().repository(),
        github().run_id()
    )
}

/// The message for Macro Alerts.
const MESSAGE: &str = "/tmp/main-guard.md";

fn report() -> Job {
    Job::default()
        .name("Open the pull request")
        .needs(vec![TRIAGE.to_string(), WEB.to_string(), CLOUD.to_string()])
        .cond(always())
        .timeout_minutes(10u32)
        .runs_on(runners::Runner::Small.to_string())
        .permissions(Permissions {
            actions: Some(Level::Read),
            contents: Some(Level::Read),
            ..Default::default()
        })
        .add_step(
            steps::checkout_action(false, false)
                .r#ref("main")
                .step()
                .zizmor_ignore(
                    ZizmorRule::Artipacked,
                    "the token is passed to git by gh, not kept by checkout",
                ),
        )
        .add_step(
            ActionsDownloadArtifact::new("Download what the guard jobs found")
                .pattern("main-guard-*")
                .path(out_dir())
                .step()
                .continue_on_error(true),
        )
        .add_step(
            Step::new("Push the branch and open the pull request")
                .run(include_str!("scripts/main_guard_report.sh"))
                .shell("bash")
                .add_env(("GH_TOKEN", vars::MAIN_GUARD_TOKEN))
                .add_env(("GUARD", out_dir()))
                .add_env(("MESSAGE", MESSAGE))
                .add_env(("RUN_URL", run_url()))
                .add_env((
                    "RESULTS",
                    format!("web={} cloud={}", WEB.result(), CLOUD.result()),
                ))
                .add_env(("GIT_COMMITTER_NAME", BOT_NAME))
                .add_env(("GIT_COMMITTER_EMAIL", BOT_EMAIL)),
        )
        .add_step(
            steps::post_to_macro_alerts(
                "Tell Macro Alerts",
                r#"message=$(cat "$MAIN_GUARD_MESSAGE")"#,
            )
            .add_env(("MAIN_GUARD_MESSAGE", MESSAGE))
            .if_condition(always()),
        )
}
