//! `Main Guard` — what runs when [`main_tests`](super::main_tests) turns `main`
//! red: it finds the commit that broke the tests and proposes the way back as
//! a pull request. Generated into `main_guard.yml`.
//!
//! `Main Tests`' last job dispatches it on a turn from green to red, with the
//! red commit, the last green one and the red run. It does not run on a push
//! or a pull request, and a run by hand takes the same three inputs.
//!
//! ```text
//!           ┌► find web ───┬──────────────► propose web ───┐
//!           │              └─► agent web ──┘               │
//! triage ───┤                                              ├─► report
//!           └► find cloud ─┬──────────────► propose cloud ─┘
//!                          └─► agent cloud ┘
//! ```
//!
//! - [`TRIAGE`] checks that the inputs name a `Main Tests` run on `main` that
//!   failed at the red commit, reads the run's JUnit reports, and starts the
//!   guard only for a suite whose report names a failed test.
//! - The find job sets the suite up and runs `scripts/main_guard.ts`: the
//!   failing tests twice at the red commit (a pass is a flake: nothing is
//!   reverted), then `git bisect` over the first-parent commits since the last
//!   green one, running only those tests. A culprit that changes a migration,
//!   infrastructure, a workflow or a Worker config is never reverted; its
//!   author fixes forward.
//! - The agent job, only when [`vars::MAIN_GUARD_AGENT`] is set, gives the
//!   agent a bounded attempt at a fix forward and keeps its patch. It holds
//!   the agent's key and no other secret, and runs no test.
//! - The propose job sets the suite up again. It keeps the agent's fix only
//!   if it keeps to the rules and the failing tests pass with exactly that
//!   tree on `main`; otherwise it reverts the culprit and keeps the revert
//!   only if they pass with it.
//! - [`REPORT`] runs no code from the repository: it checks the proposed
//!   commit, applies it to `main`, pushes the branch and opens a pull request
//!   with [`vars::MAIN_GUARD_TOKEN`], labelled `run-ci`, comments on the
//!   culprit's pull request, then tells Macro Alerts. Review and branch
//!   protection still decide whether it merges; nothing here merges or
//!   pushes to `main`.
//!
//! No job that runs the tests holds a secret. The find and propose jobs mount
//! no volume pull request jobs write: their runner has a cache tag of its
//! own, and they set Nix up without the pull request seed.

use gh_workflow::expr::typed::{
    Expr, Flag, JobHandle, JobOutput, StepHandle, StepOutput, Str, always, cancelled, github, input,
};
use gh_workflow::{
    Concurrency, Environment, Event, Job, Level, Permissions, Run, Step, Use, Workflow,
    WorkflowDispatch, WorkflowInput, ZizmorRule,
};
use xtask_paths::RuntimePath;

use crate::workflows::actions::{ActionsDownloadArtifact, ActionsUploadArtifact};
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

/// The cache tag of the find and propose jobs' runners, and the name of
/// their remote sccache: caches only they write.
const CACHE_TAG: &str = "main-guard";

/// Whether this run is of `main`'s copy of the workflow.
fn on_main() -> Expr<gh_workflow::expr::typed::Bool> {
    github().git_ref().eq("refs/heads/main")
}

/// The environment that holds `MAIN_GUARD_TOKEN` and `MAIN_GUARD_AGENT_KEY`,
/// limited to `main`, so a run of a branch's copy of this file gets neither.
const ENVIRONMENT: &str = "main-guard";

/// Who the guard's commits are by.
const BOT_NAME: &str = "main-guard";
const BOT_EMAIL: &str = "main-guard@users.noreply.github.com";

pub(crate) struct TriageOutputs {
    /// Whether a web report names a failed test.
    pub(crate) web: JobOutput<Flag>,
    /// Whether the workspace report names a failed test.
    pub(crate) cloud: JobOutput<Flag>,
}

/// The job that checks the inputs and picks the suites to bisect.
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

pub(crate) struct FindOutputs {
    /// The commit to propose a fix or revert for; empty when there is none.
    pub(crate) culprit: JobOutput<Str>,
}

struct FindStepOutputs {
    culprit: StepOutput<Str>,
}

const FIND_STEP: StepHandle<FindStepOutputs> = StepHandle::new(
    "find",
    FindStepOutputs {
        culprit: StepOutput::new("find", "culprit"),
    },
);

/// Each suite's jobs.
pub(crate) const FIND_WEB: JobHandle<FindOutputs> = JobHandle::new(
    "find_web",
    FindOutputs {
        culprit: JobOutput::new("find_web", "culprit"),
    },
);
pub(crate) const AGENT_WEB: JobHandle<()> = JobHandle::new("agent_web", ());
pub(crate) const PROPOSE_WEB: JobHandle<()> = JobHandle::new("propose_web", ());
pub(crate) const FIND_CLOUD: JobHandle<FindOutputs> = JobHandle::new(
    "find_cloud",
    FindOutputs {
        culprit: JobOutput::new("find_cloud", "culprit"),
    },
);
pub(crate) const AGENT_CLOUD: JobHandle<()> = JobHandle::new("agent_cloud", ());
pub(crate) const PROPOSE_CLOUD: JobHandle<()> = JobHandle::new("propose_cloud", ());

/// The job that opens the pull requests and tells Macro Alerts.
pub(crate) const REPORT: JobHandle<()> = JobHandle::new("report", ());

/// A suite the guard bisects, and its jobs.
struct Suite {
    /// `MAIN_GUARD_SUITE`.
    id: &'static str,
    /// The red run's report artifacts of the suite.
    reports: &'static str,
    /// What each commit needs before its tests run.
    prepare: String,
    /// Whether the red run's reports name a failed test of the suite.
    wanted: &'static JobOutput<Flag>,
    find: &'static JobHandle<FindOutputs>,
    agent: &'static JobHandle<()>,
    propose: &'static JobHandle<()>,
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
        wanted: &TRIAGE.outputs.web,
        find: &FIND_WEB,
        agent: &AGENT_WEB,
        propose: &PROPOSE_WEB,
    }
}

fn cloud_suite() -> Suite {
    Suite {
        id: "cloud",
        reports: "main-tests-report-cloud-storage",
        // An empty Postgres and Redis first, so no commit sees another's state.
        prepare: format!(
            "{}\njust setup_test_envs\n{DATE_LIVE_QUERY_CRATES}\njust initialize_dbs\njust setup_test_template",
            include_str!("scripts/main_guard_reset_databases.sh")
        ),
        wanted: &TRIAGE.outputs.cloud,
        find: &FIND_CLOUD,
        agent: &AGENT_CLOUD,
        propose: &PROPOSE_CLOUD,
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
    let workflow = Workflow::new("Main Guard")
        .permissions(reads_contents())
        .on(Event::default().workflow_dispatch(dispatch))
        // One run per red commit: a second dispatch for it waits, and one for
        // another red commit is neither held up nor replaced.
        .concurrency(
            Concurrency::new(format!("main-guard-{}", input::<Str>(RED_INPUT)))
                .cancel_in_progress(false),
        )
        .add_job(TRIAGE.id(), triage());
    [web_suite(), cloud_suite()]
        .into_iter()
        .fold(workflow, |workflow, suite| {
            workflow
                .add_job(suite.find.id(), find(&suite))
                .add_job(suite.agent.id(), agent(&suite))
                .add_job(suite.propose.id(), propose(&suite))
        })
        .add_job(REPORT.id(), report())
}

/// The red run's reports matching `pattern`, each in a directory of its own.
fn download_reports(pattern: &str) -> Step<Use> {
    ActionsDownloadArtifact::new("Download the red run's test reports")
        .pattern(pattern)
        .path(REPORTS_DIR.as_str())
        .run_id(input::<Str>(RUN_INPUT))
        .github_token(github().token())
        .step()
}

/// Where the red run's reports are downloaded to.
const REPORTS_DIR: RuntimePath<'static> = xtask_paths::runtime_path!("/tmp/main-guard-reports");
/// Where a job leaves what it found, for the next.
const OUT_DIR: RuntimePath<'static> = xtask_paths::runtime_path!("/tmp/main-guard");
/// Where the find job's artifact is downloaded to.
const FOUND_DIR: RuntimePath<'static> = xtask_paths::runtime_path!("/tmp/main-guard-found");
/// Where the agent job's artifact is downloaded to.
const AGENT_DIR: RuntimePath<'static> = xtask_paths::runtime_path!("/tmp/main-guard-agent");

fn reads_runs() -> Permissions {
    Permissions {
        actions: Some(Level::Read),
        contents: Some(Level::Read),
        ..Default::default()
    }
}

fn reads_contents() -> Permissions {
    Permissions {
        contents: Some(Level::Read),
        ..Default::default()
    }
}

fn triage() -> Job {
    Job::default()
        .name("Find the suites to bisect")
        // Only `main`'s copy of this file runs; every other job needs this one.
        .cond(on_main())
        .timeout_minutes(5u32)
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .permissions(reads_runs())
        .add_output(TRIAGE.outputs.web.name(), READ.outputs.web.read())
        .add_output(TRIAGE.outputs.cloud.name(), READ.outputs.cloud.read())
        .add_step(download_reports("main-tests-report-*"))
        .add_step(
            Step::new("Check the inputs and read the reports")
                .run(steps::node_script_calling(
                    include_str!("scripts/main_guard.ts"),
                    "triageStep",
                ))
                .id(READ.id())
                .shell("bash")
                // Reads the red run, to check it is a Main Tests run at the red commit.
                .add_env(("GH_TOKEN", github().token()))
                .add_env(("MAIN_GUARD_REPORTS", REPORTS_DIR.as_str()))
                .add_env(("MAIN_GUARD_RED", input::<Str>(RED_INPUT)))
                .add_env(("MAIN_GUARD_GREEN", input::<Str>(GREEN_INPUT)))
                .add_env(("MAIN_GUARD_RUN_ID", input::<Str>(RUN_INPUT))),
        )
}

/// A job that runs `suite`'s tests: its runner, services and setup, and no
/// secret.
fn suite_job(suite: &Suite, name: String) -> Job {
    let job = Job::default()
        .name(name)
        .timeout_minutes(150u32)
        .permissions(reads_contents())
        .add_env(("CI", "true"));
    match suite.id {
        "web" => job
            .runs_on(runners::Runner::Mid.with_cache_tag(CACHE_TAG))
            .add_step(checkout())
            .add_step(steps::mount_web_cache_volume(false))
            .add_step(steps::setup_nix())
            .add_step(steps::setup_reqs_web("Setup", false)),
        _ => job
            .runs_on(runners::Runner::Large.with_cache_tag(CACHE_TAG))
            .add_env(("REDIS_URI", "redis://127.0.0.1:6379"))
            // The profile `Main Tests` runs it with (`.config/nextest.toml`).
            .add_env(("NEXTEST_PROFILE", "ci"))
            .add_env(("NEXTEST_TEST_THREADS", vars::NEXTEST_TEST_THREADS))
            .map(with_test_compile_env)
            .add_env(("SCCACHE_IDLE_TIMEOUT", "0"))
            .add_service("postgres", postgres_service())
            .add_service("redis", redis_service())
            .add_step(checkout())
            .add_step(steps::mount_cache_volume())
            .add_step(steps::setup_nix())
            .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
            // No remote cache: compiled objects and code-mode assets stay on
            // the job's own volume, and no test sees the Namespace workspace
            // token a remote cache needs.
            .add_step(steps::start_sccache_server())
            .add_step(steps::code_mode_assets().add_env(("CODE_MODE_ASSETS_LOCAL", "true")))
            .add_step(configure_postgres()),
    }
}

/// What a job left for `suite` in [`OUT_DIR`].
fn out_dir(suite: &Suite) -> String {
    format!("{}/{}", OUT_DIR.as_str(), suite.id)
}

/// Uploads what the job left for `suite` as `name`, replacing the artifact
/// of an earlier attempt of the job.
fn upload(name: String, suite: &Suite) -> Step<Use> {
    ActionsUploadArtifact::new(&format!("Upload {name} artifact"), out_dir(suite))
        .name(&name)
        .if_no_files_found("error")
        .overwrite("true")
        .retention_days(14)
        .step()
}

/// Downloads this run's artifact `name` to `path`.
fn download(name: String, path: RuntimePath<'static>) -> Step<Use> {
    ActionsDownloadArtifact::new(&format!("Download {name}"))
        .name(&name)
        .path(path.as_str())
        .step()
}

/// The suite's find job: the flake check, the bisect and the protected paths.
fn find(suite: &Suite) -> Job {
    suite_job(suite, format!("Find the culprit in the {} suite", suite.id))
        // Reads the red run's reports.
        .permissions(reads_runs())
        .add_needs(TRIAGE.id())
        .cond(suite.wanted.read().is_set())
        .add_output(
            suite.find.outputs.culprit.name(),
            FIND_STEP.outputs.culprit.read(),
        )
        .add_step(download_reports(suite.reports))
        .add_step(
            guard_step("Find the culprit", suite, "main")
                .id(FIND_STEP.id())
                .add_env(("MAIN_GUARD_REPORTS", REPORTS_DIR.as_str())),
        )
        .add_step(upload(format!("main-guard-found-{}", suite.id), suite))
}

/// The suite's agent job: a fix forward from the optional agent, as a patch.
fn agent(suite: &Suite) -> Job {
    Job::default()
        .name(format!("Try a fix for the {} suite", suite.id))
        .add_needs(suite.find.id())
        .cond(
            suite
                .find
                .outputs
                .culprit
                .read()
                .ne("")
                .and(Expr::<Str>::from(vars::MAIN_GUARD_AGENT).ne("")),
        )
        .timeout_minutes(30u32)
        .runs_on(runners::Runner::Mid.to_string())
        .permissions(reads_contents())
        // The key is the environment's secret, which only `main` can use.
        .environment(Environment {
            name: ENVIRONMENT.to_string(),
            url: None,
        })
        .add_step(checkout())
        .add_step(download(
            format!("main-guard-found-{}", suite.id),
            FOUND_DIR,
        ))
        .add_step(
            Step::new("Ask the agent for a fix")
                .run(steps::node_script_calling(
                    include_str!("scripts/main_guard.ts"),
                    "agentStep",
                ))
                .shell("bash")
                .add_env(("MAIN_GUARD_FOUND", FOUND_DIR.as_str()))
                .add_env(("MAIN_GUARD_OUT", out_dir(suite)))
                .add_env(("MAIN_GUARD_AGENT", vars::MAIN_GUARD_AGENT))
                .add_env(("MAIN_GUARD_AGENT_MINUTES", "20"))
                .add_env(("MAIN_GUARD_AGENT_KEY", vars::MAIN_GUARD_AGENT_KEY)),
        )
        .add_step(upload(format!("main-guard-patch-{}", suite.id), suite))
}

/// The suite's propose job: the agent's fix or a revert, checked with the
/// failing tests on `main`.
fn propose(suite: &Suite) -> Job {
    suite_job(suite, format!("Propose a fix for the {} suite", suite.id))
        .needs(vec![suite.find.to_string(), suite.agent.to_string()])
        // Whether the agent ran, finished or was skipped; only from a find
        // job that succeeded, so a failed upload leaves no stale culprit.
        .cond(
            (!cancelled())
                .and(suite.find.result().eq("success"))
                .and(suite.find.outputs.culprit.read().ne("")),
        )
        .add_step(download(
            format!("main-guard-found-{}", suite.id),
            FOUND_DIR,
        ))
        .add_step(
            download(format!("main-guard-patch-{}", suite.id), AGENT_DIR)
                .if_condition(suite.agent.result().eq("success")),
        )
        .add_step(
            guard_step("Propose a fix or revert", suite, "proposeStep")
                .add_env(("MAIN_GUARD_FOUND", FOUND_DIR.as_str()))
                .add_env(("MAIN_GUARD_AGENT_OUT", AGENT_DIR.as_str()))
                .add_env(("GIT_AUTHOR_NAME", BOT_NAME))
                .add_env(("GIT_AUTHOR_EMAIL", BOT_EMAIL))
                .add_env(("GIT_COMMITTER_NAME", BOT_NAME))
                .add_env(("GIT_COMMITTER_EMAIL", BOT_EMAIL)),
        )
        .add_step(upload(format!("main-guard-{}", suite.id), suite))
}

/// `main` with its history, so bisect can walk it and reverts start from
/// `origin/main`. No credentials are kept.
fn checkout() -> Step<Use> {
    steps::checkout_action(true, false).r#ref("main").step()
}

/// Runs `function` of the guard script over `suite`, with no secret.
fn guard_step(name: &str, suite: &Suite, function: &str) -> Step<Run> {
    Step::new(name)
        .run(steps::node_script_calling(
            include_str!("scripts/main_guard.ts"),
            function,
        ))
        .shell("bash")
        .add_env(("MAIN_GUARD_SUITE", suite.id))
        .add_env(("MAIN_GUARD_OUT", out_dir(suite)))
        .add_env(("MAIN_GUARD_RED", input::<Str>(RED_INPUT)))
        .add_env(("MAIN_GUARD_GREEN", input::<Str>(GREEN_INPUT)))
        .add_env(("MAIN_GUARD_PREPARE", suite.prepare.as_str()))
        .add_env(("MAIN_GUARD_RUN_URL", red_run_url()))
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
    let guards = [
        ("find-web", FIND_WEB.id(), FIND_WEB.result()),
        ("agent-web", AGENT_WEB.id(), AGENT_WEB.result()),
        ("propose-web", PROPOSE_WEB.id(), PROPOSE_WEB.result()),
        ("find-cloud", FIND_CLOUD.id(), FIND_CLOUD.result()),
        ("agent-cloud", AGENT_CLOUD.id(), AGENT_CLOUD.result()),
        ("propose-cloud", PROPOSE_CLOUD.id(), PROPOSE_CLOUD.result()),
    ];
    let results = guards
        .iter()
        .map(|(name, _, result)| format!("{name}={result}"))
        .collect::<Vec<_>>()
        .join(" ");
    let needs = std::iter::once(TRIAGE.id())
        .chain(guards.iter().map(|(_, id, _)| *id))
        .map(String::from)
        .collect::<Vec<_>>();
    Job::default()
        .name("Open the pull request")
        .needs(needs)
        .cond((!cancelled()).and(on_main()))
        // The token is the environment's secret, which only `main` can use.
        .environment(Environment {
            name: ENVIRONMENT.to_string(),
            url: None,
        })
        .timeout_minutes(10u32)
        .runs_on(runners::Runner::Small.to_string())
        .permissions(reads_contents())
        .add_step(
            // Every commit and tree of `main`, to check the culprit and
            // rebuild a revert; blobs as needed.
            steps::checkout_action(true, false)
                .r#ref("main")
                .filter("blob:none")
                .step()
                .zizmor_ignore(
                    ZizmorRule::Artipacked,
                    "the token is passed to git by gh, not kept by checkout",
                ),
        )
        .add_step(
            ActionsDownloadArtifact::new("Download what the guard jobs found")
                .pattern("main-guard-*")
                .path(OUT_DIR.as_str())
                .step()
                .continue_on_error(true),
        )
        .add_step(
            Step::new("Push the branch and open the pull request")
                .run(include_str!("scripts/main_guard_report.sh"))
                .shell("bash")
                .add_env(("GH_TOKEN", vars::MAIN_GUARD_TOKEN))
                .add_env(("GUARD", OUT_DIR.as_str()))
                .add_env(("MESSAGE", MESSAGE))
                .add_env(("RUN_URL", run_url()))
                .add_env(("RESULTS", results))
                .add_env(("MAIN_GUARD_RED", input::<Str>(RED_INPUT)))
                .add_env(("MAIN_GUARD_GREEN", input::<Str>(GREEN_INPUT)))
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
