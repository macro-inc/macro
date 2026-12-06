//! `conventions code check` — repo convention lints, generated into
//! `code_check_conventions.yml`. `PR CI` calls it only when [`PATHS`] changed,
//! and `CI gate` reads the call's result, so it has no path-check or roll-up
//! job of its own.
//!
//! Runs `ast-grep scan` over the custom structural rules in `rules/ast-grep`
//! (config: `sgconfig.yml` at the repo root). The scan fails only on
//! `severity: error` findings; `warning`/`hint` rules surface through
//! CodeRabbit's ast-grep integration on changed code instead. The rules encode
//! conventions from `docs/development/style-guide.md` at the repo root.
//!
//! Also runs `checks/run.py`, the repository rules written as Python scripts
//! in `checks/checks/` (see `checks/README.md`).

use gh_workflow::{Event, Job, Level, Permissions, Run, Step, Workflow, WorkflowCall};
use xtask_paths::RepoGlob;

use crate::workflows::{runners, steps, vars};

/// Files whose change makes `PR CI` call this workflow.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("crates/**"),
    xtask_paths::repo_glob!("services/**"),
    xtask_paths::repo_glob!("tooling/**"),
    xtask_paths::repo_glob!("apps/web/**"),
    xtask_paths::repo_glob!("packages/**"),
    xtask_paths::repo_glob!("rules/**"),
    xtask_paths::repo_glob!("checks/**"),
    // checks/checks/python/agents_md_guardrails.py checks AGENTS.md / CLAUDE.md / .agents/rules/.
    xtask_paths::repo_glob!("CLAUDE.md"),
    xtask_paths::repo_glob!("AGENTS.md"),
    xtask_paths::repo_glob!("**/AGENTS.md"),
    xtask_paths::repo_glob!("**/CLAUDE.md"),
    xtask_paths::repo_glob!(".agents/rules/**"),
    // checks/checks/python/native_build_inputs.py reads the desktop builds' Nix source lists.
    xtask_paths::repo_glob!("nix/tauri-desktop.nix"),
    // checks/checks/python/compose_host_ports.py reads every Compose file.
    xtask_paths::repo_glob!("**/*compose*.yml"),
    xtask_paths::repo_glob!("**/*compose*.yaml"),
    // Read at compile time by cache-schema and listed in both desktop Nix source lists.
    xtask_paths::repo_glob!("static_assets/schema.graphql"),
    xtask_paths::repo_glob!("Cargo.toml"),
    xtask_paths::repo_glob!("sgconfig.yml"),
    xtask_paths::repo_glob!(".github/actions/teardown-nix/**"),
    xtask_paths::repo_glob!(".github/workflows/code_check_conventions.yml"),
];

/// ast-grep is fetched with bunx, so this shares the `web-ci` bun cache volume
/// the way the infra checks do.
fn conventions_runner() -> runners::RunnerLabel {
    runners::Runner::Small.with_cache_tag(vars::WEB_CI_CACHE_TAG)
}

/// Build the workflow.
pub fn code_check_conventions() -> Workflow {
    Workflow::new("conventions code check")
        // Read-only: the workflow only checks out code and runs a scan.
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_call(WorkflowCall::default()))
        .add_job("ast-grep", ast_grep())
        .add_job("checks", checks())
}

fn ast_grep() -> Job {
    Job::default()
        .timeout_minutes(15u32)
        .name("ast-grep Conventions")
        .runs_on(conventions_runner())
        .add_step(steps::checkout(false, false))
        .add_step(steps::mount_web_cache_volume(false))
        .add_step(steps::setup_nix())
        .add_step(steps::setup_dev_shell())
        .add_step(run_ast_grep())
        .add_step(steps::teardown_nix())
}

fn run_ast_grep() -> Step<Run> {
    Step::new("Run ast-grep").run("bunx --yes @ast-grep/cli@0.44.1 scan")
}

/// The checks use only the Python standard library, so the job needs no Nix
/// dev shell: the runner's `python3` is enough.
fn checks() -> Job {
    Job::default()
        .timeout_minutes(5u32)
        .name("Repository checks")
        .runs_on(runners::Runner::Small.to_string())
        .add_step(steps::checkout(false, false))
        .add_step(Step::new("Run checks").run("python3 checks/run.py"))
}
