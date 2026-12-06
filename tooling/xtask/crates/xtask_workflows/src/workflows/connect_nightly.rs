//! `Connect nightly` — Macro Connect's long fuzz run: every Connect package's
//! tests (`connect/tooling/test.sh`) with many more fuzz iterations than other
//! runs, against the mock vendors on loopback, then every `connect bug:` test,
//! each of which must still fail (`connect/tooling/known-bugs.sh`). Generated
//! into `connect_nightly.yml`; the file name is read by tooling that looks up
//! the latest nightly run, so keep it.
//!
//! 06:00 UTC, and by hand with a `seed` to replay and `iters` per test. No
//! secrets, no real vendors, and it posts nowhere: a failure is a red run,
//! whose log prints the line that replays it locally.

use gh_workflow::expr::typed::{Str, cancelled, github, input};
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Run, Schedule, Step, Workflow, WorkflowDispatch,
    WorkflowInput,
};

use crate::workflows::{
    code_check_cloud_storage, runners,
    steps::{self, FluentBuilder},
    vars,
};

#[cfg(test)]
mod test;

/// 06:00 UTC.
pub(crate) const NIGHTLY: &str = "0 6 * * *";

/// Fuzz iterations per test when nobody asks for another number.
pub(crate) const DEFAULT_ITERS: &str = "20000";

/// Build the workflow.
pub fn connect_nightly() -> Workflow {
    Workflow::new("Connect nightly")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .add_schedule(Schedule::new(NIGHTLY))
            .workflow_dispatch(
                WorkflowDispatch::default()
                    .add_input(
                        "seed",
                        WorkflowInput::string()
                            .description("Fuzz seed to replay; default is this run's ID")
                            .required(false),
                    )
                    .add_input(
                        "iters",
                        WorkflowInput::string()
                            .description("Fuzz iterations per test")
                            .required(false)
                            .default(DEFAULT_ITERS),
                    ),
            ))
        .concurrency(Concurrency::new("connect-nightly").cancel_in_progress(false))
        .map(vars::with_global_env)
        .add_job("fuzz", fuzz())
}

/// The fuzz run, then the known bugs, on the runner and cache `Main Tests`
/// uses.
fn fuzz() -> Job {
    Job::default()
        .name("Connect fuzz and known bugs")
        .timeout_minutes(180u32)
        .runs_on(runners::Runner::Large.with_cache_tag(vars::CI_CACHE_TAG))
        .map(code_check_cloud_storage::with_test_compile_env)
        .add_env(("SQLX_OFFLINE", "true"))
        .add_env(("SCCACHE_IDLE_TIMEOUT", "0"))
        .add_step(steps::checkout(false, false))
        .add_step(steps::mount_cache_volume())
        .add_step(steps::reuse_cargo_target())
        .add_step(steps::setup_nix_with_seed())
        .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
        .add_step(steps::configure_namespace_sccache(vars::CI_SCCACHE_NAME))
        .add_step(steps::start_sccache_server())
        .add_step(run_fuzz())
        .add_step(
            Step::new("known bugs still fail")
                .run("connect/tooling/known-bugs.sh")
                .if_condition(!cancelled()),
        )
        .add_step(steps::show_sccache_stats())
        .add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

/// Every Connect test at the chosen seed and iterations; on failure the log
/// says how to replay it.
fn run_fuzz() -> Step<Run> {
    Step::new("fuzz")
        .run(include_str!("scripts/connect_nightly_fuzz.sh"))
        .add_env(("SEED_INPUT", input::<Str>("seed")))
        .add_env(("ITERS_INPUT", input::<Str>("iters")))
        .add_env(("RUN_ID", github().run_id()))
}
