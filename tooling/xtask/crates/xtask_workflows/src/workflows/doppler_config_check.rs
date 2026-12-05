//! `Doppler Config Check` — the live Doppler config-contract check, after a
//! push to `main`. Generated into `doppler_config_check.yml`.
//!
//! A handful of services ship a `doppler_config` binary that loads the
//! service's `Config` from its Doppler project's dev *and prd* configs
//! (`xtask doppler-bins` picks the ones a change affects). It used to run in
//! `PR CI`, with `DOPPLER_TOKEN`: but the binary is code from the change under
//! test, so any PR could print production secrets. It runs here instead, on
//! reviewed and merged code, with `main`'s own caches and no Nix seed that
//! pull requests write. A broken contract shows as a red run on `main`
//! before the services restart on it.
//!
//! A push compares with the commit before it (`github.event.before`); a run
//! by hand validates every service.

use gh_workflow::expr::typed::{Str, github};
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Push, Run, Step, Workflow, WorkflowDispatch,
};
use xtask_paths::RepoGlob;

use crate::workflows::code_check_cloud_storage::{
    compute_changed_files, compute_doppler_bins, validate_doppler_configs, with_check_env,
};
use crate::workflows::steps::FluentBuilder;
use crate::workflows::{runners, steps, vars};

#[cfg(test)]
mod test;

/// The generated file.
pub(crate) const FILE: &str = "doppler_config_check.yml";

/// Files whose change can break a service's Doppler config contract: a
/// superset of what `xtask doppler-bins` checks, so the trigger never hides a
/// bin.
pub(crate) const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!(".github/services-config.json"),
    xtask_paths::repo_glob!("**/src/config.rs"),
    xtask_paths::repo_glob!("**/src/doppler_config.rs"),
    xtask_paths::repo_glob!("**/Cargo.toml"),
    xtask_paths::repo_glob!("tooling/xtask/crates/xtask_doppler_bins/**"),
    xtask_paths::repo_glob!(".github/workflows/doppler_config_check.yml"),
];

/// Its own cache volume and remote sccache: written only by this workflow on
/// `main`, so no pull request job's output reaches a job holding the token.
const CACHE_TAG: &str = "doppler-config";

/// Build the workflow.
pub fn doppler_config_check() -> Workflow {
    let push = PATHS
        .iter()
        .fold(Push::default().add_branch("main"), |push, path| {
            push.add_path(path.as_str())
        });
    Workflow::new("Doppler Config Check")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .push(push)
            .workflow_dispatch(WorkflowDispatch::default()))
        .concurrency(Concurrency::new("doppler-config-check").cancel_in_progress(false))
        .map(vars::with_global_env)
        .add_job("doppler-config", job())
}

fn job() -> Job {
    Job::default()
        .name("Validate Doppler configs")
        .timeout_minutes(30u32)
        // A run by hand of another branch would run that branch's code with
        // the token.
        .cond(github().git_ref().eq("refs/heads/main"))
        .runs_on(runners::Runner::RustCi.with_cache_tag(CACHE_TAG))
        .map(with_check_env)
        .add_step(steps::checkout_action(true, false))
        // Before the dev shell: its LD_LIBRARY_PATH points the runner's
        // git-remote-https at Nix's glibc, which aborts `git fetch`.
        .add_step(
            compute_changed_files().add_env(("MAIN_TESTS_BASE", github().event::<Str>("before"))),
        )
        .add_step(validate_everything_by_hand())
        .add_step(steps::mount_cache_volume())
        .add_step(steps::reuse_cargo_target())
        .add_step(steps::setup_nix())
        .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
        .add_step(steps::configure_namespace_sccache(CACHE_TAG))
        .add_step(steps::code_mode_assets().add_env(("CODE_MODE_ASSETS_LOCAL", "true")))
        .add_step(compute_doppler_bins())
        .add_step(validate_doppler_configs())
        .add_step(steps::show_sccache_stats())
        .add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

/// With no commit to compare with (a run by hand, or the first push of a
/// branch), report the service inventory changed: `xtask doppler-bins` then
/// picks every service.
fn validate_everything_by_hand() -> Step<Run> {
    Step::new("Validate every service without a base")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            if [ ! -s /tmp/changed-files ]; then
              echo "No commit to compare with; validating every service"
              echo .github/services-config.json > /tmp/changed-files
            fi
        "#})
        .shell("bash")
}
