//! `Agent language check` — the SDK program language's parser and analyzer
//! (`crates/ai/code_mode/agent_language`): its tests, the differential harness against
//! TypeScript's parser and the pinned Deno's transpiler on the curated corpus
//! and on generated programs, and 30 s of each fuzz target from its committed
//! corpus (stable toolchain, `RUSTC_BOOTSTRAP=1`). Generated into
//! `agent_language_check.yml`.
//!
//! `PR CI` calls it when the crate or its recipes change. It runs in a few
//! minutes; the long runs (upstream corpora, long fuzzing, mutants) are in
//! `agent_language_nightly.yml`.

use gh_workflow::{
    Event, Job, Level, Permissions, Run, Step, Workflow, WorkflowCall, WorkflowDispatch,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::DenolandSetupDeno;
use crate::workflows::{runners, steps, vars};

/// Files whose change makes `PR CI` call this workflow.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("crates/ai/code_mode/agent_language/**"),
    // The one kind-table loader the analyzer uses, and the table's generator.
    xtask_paths::repo_glob!("crates/ai/code_mode/sdk_catalog/**"),
    xtask_paths::repo_glob!("packages/sdk-mcp/scripts/kind-table.ts"),
    xtask_paths::repo_glob!("tooling/just/agent_language.just"),
    xtask_paths::repo_glob!(".github/workflows/agent_language_check.yml"),
];

/// The Deno the code execution runtime pins; the harness's judges run on it.
pub const DENO_VERSION: &str = "2.9.6";

/// Generated and mutated programs the check runs through the harness.
const GENERATED_PROGRAMS: u32 = 500;

/// Build the workflow.
pub fn agent_language_check() -> Workflow {
    Workflow::new("Agent language check")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .workflow_call(WorkflowCall::default())
            .workflow_dispatch(WorkflowDispatch::default()))
        .add_job("check", check())
}

/// The Rust CI runner and dev shell, with Deno beside them. Close the job
/// with [`finish`].
pub fn language_job(name: &str, minutes: u32) -> Job {
    Job::default()
        .name(name)
        .timeout_minutes(minutes)
        .runs_on(runners::Runner::RustCi.with_cache_tag(vars::CI_CACHE_TAG))
        .add_step(steps::checkout(false, false))
        .add_step(steps::mount_cache_volume())
        .add_step(steps::reuse_cargo_target())
        .add_step(steps::setup_nix_with_seed())
        .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
        .add_step(steps::configure_namespace_sccache(vars::CI_SCCACHE_NAME))
        // The tests' real-table cases build `code_mode_assets` (through
        // `sdk_catalog`'s `embedded` feature); the fuzz crate does not.
        .add_step(steps::code_mode_assets())
        .add_step(
            DenolandSetupDeno::new("Set up Deno")
                .deno_version(DENO_VERSION)
                .step(),
        )
}

/// Tears down Nix and seals the kept cargo target, as every job on the shared
/// volume does.
pub fn finish(job: Job) -> Job {
    job.add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

fn check() -> Job {
    finish(
        language_job("Agent language", 40)
            .add_step(Step::new("Test").run("cargo test -p agent_language"))
            .add_step(differential())
            .add_step(generated())
            .add_step(Step::new("Fuzz each target for 30 s").run("just agent-language-fuzz 30")),
    )
}

/// The curated corpus and the hand cases, with expected codes.
fn differential() -> Step<Run> {
    Step::new("Differential (curated corpus and cases)").run("just agent-language-differential")
}

/// Generated programs (all in the language) and one-step mutations of them.
fn generated() -> Step<Run> {
    Step::new("Differential (generated programs)").run(format!(
        "just agent-language-generated {GENERATED_PROGRAMS}"
    ))
}
