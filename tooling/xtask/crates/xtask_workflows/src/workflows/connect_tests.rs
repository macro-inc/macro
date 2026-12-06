//! `Connect tests` — Macro Connect's checks that are not plain Rust tests: the
//! mock-vendor stack with every live app, the known-bugs parser, the
//! port-retry check, the offline query data, and the bun tools' tests.
//! Generated into `connect_tests.yml`. Connect's Rust tests run in `Main
//! Tests` with every other crate's (`.config/nextest.toml` group
//! `connect-db`).
//!
//! Each step calls the script a developer runs (`connect/tooling/`,
//! `just connect-*`), so what CI runs is what runs locally. Nothing here
//! reaches a real vendor: `integration.sh` reads vendors' metadata, so it is a
//! person's check and refuses to run in CI.
//!
//! It runs on pushes to `main` that change what the stack is built from, and
//! by hand (`workflow_dispatch`). Never on pull requests, and it posts nowhere:
//! a failure is a red run. The push paths are the workspace directories the
//! three Connect binaries build from, read from
//! `.github/workspace-dep-closures.json` when rendering, so after `just hakari`
//! or a dependency change moves those closures, `cargo x workflows` updates
//! this file (and `check generated workflows` asks for it).

use std::collections::BTreeSet;

use anyhow::{Context, Result};
use gh_workflow::{Event, Job, Level, Permissions, Push, Step, Workflow, WorkflowDispatch};

use crate::workflows::{
    code_check_cloud_storage, email_e2e, runners,
    steps::{self, FluentBuilder},
    vars,
};

#[cfg(test)]
mod test;

/// The workspace dependency closures, written by `cargo x deps`.
pub(crate) const CLOSURES: xtask_paths::RepoFile<'static> =
    xtask_paths::repo_file!(".github/workspace-dep-closures.json");

/// The packages whose binaries the stack runs: the service (`connect_api`),
/// the mock vendors and the integration runner.
pub(crate) const STACK_PACKAGES: [&str; 3] = [
    "connect_service",
    "connect_vendor_mock",
    "connect_integration",
];

/// In every closure and changed by every dependency bump; `Main Tests` scopes
/// those for Connect's Rust tests.
const WORKSPACE_HACK: &str = "crates/workspace-hack";

/// What else the jobs read: the tooling, its compose file and recipes, this
/// workflow and the toolchain. (The m6 test also reads
/// `connect/docs/catalog.md`; a path filter must match a file that exists, so
/// it joins this list in the change that has both.)
const OTHER_PATHS: [&str; 6] = [
    "connect/tooling/**",
    "connect/docs/catalog.md",
    "connect/docker-compose.yml",
    "tooling/just/connect.just",
    ".github/workflows/connect_tests.yml",
    "rust-toolchain.toml",
];

/// Build the workflow.
pub fn connect_tests() -> Result<Workflow> {
    let mut push = Push::default().add_branch("main");
    for path in push_paths()? {
        push = push.add_path(path);
    }
    Ok(Workflow::new("Connect tests")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .push(push)
            .workflow_dispatch(WorkflowDispatch::default()))
        .concurrency(email_e2e::concurrency("connect-tests"))
        .map(vars::with_global_env)
        .add_job("mock-stack", mock_stack())
        .add_job("query-data", query_data())
        .add_job("tooling", tooling()))
}

/// The push filter: every directory in the stack's closures, then
/// [`OTHER_PATHS`].
pub(crate) fn push_paths() -> Result<Vec<String>> {
    let path = xtask_paths::repo_root().join(CLOSURES.as_str());
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let json: serde_json::Value =
        serde_json::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    let mut dirs = BTreeSet::new();
    for package in STACK_PACKAGES {
        let closure = json["closures"][package].as_array().with_context(|| {
            format!(
                "{} has no closure for {package}; run `just hakari` and `cargo x deps`",
                CLOSURES.as_str()
            )
        })?;
        for dir in closure {
            let dir = dir
                .as_str()
                .with_context(|| format!("{package}'s closure lists a non-string"))?;
            if dir != WORKSPACE_HACK {
                dirs.insert(format!("{dir}/**"));
            }
        }
    }
    Ok(dirs
        .into_iter()
        .chain(OTHER_PATHS.iter().map(|path| (*path).to_owned()))
        .collect())
}

/// A Rust job: the runner, cache and dev shell of `Main Tests`, so its
/// sccache keys match.
fn rust_job(name: &str, minutes: u32) -> Job {
    Job::default()
        .name(name)
        .timeout_minutes(minutes)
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
}

/// Close a [`rust_job`]: sccache stats, then the Nix and target teardown.
fn finish_rust_job(job: Job) -> Job {
    job.add_step(steps::show_sccache_stats())
        .add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

/// The mock-vendor stack and what runs on it. Each check starts its own
/// Postgres 17 from `connect/docker-compose.yml` (`connect/tooling/lib/db.sh`).
fn mock_stack() -> Job {
    finish_rust_job(
        rust_job("Connect mock stack", 60)
            .add_step(Step::new("known-bugs parser").run("connect/tooling/known-bugs.test.sh"))
            .add_step(Step::new("mock stack, every live app").run("connect/tooling/local.sh check"))
            .add_step(Step::new("a taken port is retried").run("connect/tooling/local.test.sh")),
    )
}

/// `connect_store`'s `.sqlx` matches its queries and migrations. A notice
/// until that crate has one.
fn query_data() -> Job {
    finish_rust_job(rust_job("Connect query data", 30).add_step(
        Step::new("query data is current").run(include_str!("scripts/connect_query_data.sh")),
    ))
}

/// The bun tools' tests. They import only `bun:` and `node:` modules, so no
/// install and no Nix; the Bun the dev shell has.
fn tooling() -> Job {
    Job::default()
        .name("Connect tooling tests")
        .timeout_minutes(10u32)
        .runs_on(runners::Runner::Small.to_string())
        .add_step(steps::checkout(false, false))
        .add_step(steps::setup_bun_pinned())
        .add_step(Step::new("bun tools' tests").run("bun test ./connect/tooling"))
}
