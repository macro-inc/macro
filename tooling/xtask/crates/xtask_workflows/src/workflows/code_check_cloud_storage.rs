//! `cloud storage code check` — cargo fmt/clippy/test for the cloud-storage
//! workspace on pull requests. Generated into `code-check-cloud-storage.yml`.
//!
//! Ported from the hand-written workflow, with two infra changes: the runners
//! moved to Namespace profiles, and compiled objects moved off the S3/local
//! volume backends onto Namespace's official remote sccache (so there are no
//! AWS credentials anywhere).
//!
//! `path-check` (no Rust compile on a warm binary cache) starts `check` (fmt +
//! clippy), `doppler-config`, and `graphql-schema-compat`. The nextest suite is
//! built here but is not a PR check: `cloud_storage_tests` runs it for
//! `main_tests` after a push to `main`, over the packages the changes since
//! `main` last passed affect.
//!
//! No job builds the services' real binaries: the test job compiles each
//! service's library, and the push to `main` deploys dev from real builds, so a
//! failure only a real build finds (a recursion limit overflow while
//! instantiating a `run` body) shows up in that deploy.

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, Num, StepHandle, StepOutput, Str, always, cancelled,
    env, github, matrix, steps as steps_context,
};
use gh_workflow::{
    Container, Env, Event, Job, Port, Run, Step, Strategy, Workflow, WorkflowCall,
    WorkflowCallSecret,
};
use xtask_paths::RuntimePath;

use crate::workflows::actions::{DenolandSetupDeno, DornyPathsFilter};
use crate::workflows::{
    runners,
    steps::{self, FluentBuilder},
    vars,
};

#[cfg(test)]
mod test;

pub(crate) struct PathCheckOutputs {
    /// Whether the cloud storage checks should run at all.
    should_run: JobOutput<Flag>,
    /// Whether a change could affect a service's Doppler config contract.
    doppler_candidates: JobOutput<Flag>,
    /// Whether RPC TLS or KMS certificate issuance changed.
    rpc_kms_interop: JobOutput<Flag>,
    /// Whether vendored sqlx-core pool code or its regression test changed.
    sqlx_core_pool: JobOutput<Flag>,
    /// Whether the GraphQL schema or its compat check changed.
    graphql_schema: JobOutput<Flag>,
    /// The nextest package set: `all`, `none`, or package names.
    rust_packages: JobOutput<Str>,
    /// Whether the change needs no tests run.
    skip_tests: JobOutput<Flag>,
    /// Whether the change touches sqlx query data (`.sqlx`).
    query_data: JobOutput<Flag>,
}

pub(crate) const PATH_CHECK: JobHandle<PathCheckOutputs> = JobHandle::new(
    "path-check",
    PathCheckOutputs {
        should_run: JobOutput::new("path-check", "should_run"),
        doppler_candidates: JobOutput::new("path-check", "doppler_candidates"),
        rpc_kms_interop: JobOutput::new("path-check", "rpc_kms_interop"),
        sqlx_core_pool: JobOutput::new("path-check", "sqlx_core_pool"),
        graphql_schema: JobOutput::new("path-check", "graphql_schema"),
        rust_packages: JobOutput::new("path-check", "rust_packages"),
        skip_tests: JobOutput::new("path-check", "skip_tests"),
        query_data: JobOutput::new("path-check", "query_data"),
    },
);

const CHECK: JobHandle<()> = JobHandle::new("check", ());
const DOPPLER_CONFIG: JobHandle<()> = JobHandle::new("doppler-config", ());
pub(crate) const TEST: JobHandle<()> = JobHandle::new("test", ());
const GRAPHQL_SCHEMA_COMPAT: JobHandle<()> = JobHandle::new("graphql-schema-compat", ());

struct FilterOutputs {
    /// The `should_run` filter's match.
    should_run: StepOutput<Flag>,
    /// The `doppler_candidates` filter's match.
    doppler_candidates: StepOutput<Flag>,
    /// The `rpc_kms_interop` filter's match.
    rpc_kms_interop: StepOutput<Flag>,
    /// The `sqlx_core_pool` filter's match.
    sqlx_core_pool: StepOutput<Flag>,
    /// The `graphql_schema` filter's match.
    graphql_schema: StepOutput<Flag>,
    /// The `query_data` filter's match.
    query_data: StepOutput<Flag>,
    /// The `suite_changed` filter's match: against a base commit only, the
    /// files that decide how `Main Tests` runs this suite changed.
    suite_changed: StepOutput<Flag>,
}

const FILTER: StepHandle<FilterOutputs> = StepHandle::new(
    "filter",
    FilterOutputs {
        should_run: StepOutput::new("filter", "should_run"),
        doppler_candidates: StepOutput::new("filter", "doppler_candidates"),
        rpc_kms_interop: StepOutput::new("filter", "rpc_kms_interop"),
        sqlx_core_pool: StepOutput::new("filter", "sqlx_core_pool"),
        graphql_schema: StepOutput::new("filter", "graphql_schema"),
        query_data: StepOutput::new("filter", "query_data"),
        suite_changed: StepOutput::new("filter", "suite_changed"),
    },
);

struct NextestFilterOutputs {
    /// The package set nextest and clippy run on.
    rust_packages: StepOutput<Str>,
    /// Whether no tests need to run.
    skip_tests: StepOutput<Flag>,
}

const NEXTEST_FILTER: StepHandle<NextestFilterOutputs> = StepHandle::new(
    "nextest-filter",
    NextestFilterOutputs {
        rust_packages: StepOutput::new("nextest-filter", "rust_packages"),
        skip_tests: StepOutput::new("nextest-filter", "skip_tests"),
    },
);

struct DopplerBinsOutputs {
    /// The Doppler config binaries the change affects.
    doppler_config_bins: StepOutput<Str>,
}

const DOPPLER_BINS: StepHandle<DopplerBinsOutputs> = StepHandle::new(
    "doppler-bins",
    DopplerBinsOutputs {
        doppler_config_bins: StepOutput::new("doppler-bins", "doppler_config_bins"),
    },
);

/// Build the workflow.
pub fn code_check_cloud_storage() -> Workflow {
    Workflow::new("cloud storage code check")
        .on(
            Event::default().workflow_call(WorkflowCall::default().add_secret(
                vars::DOPPLER_TOKEN.0,
                WorkflowCallSecret::default().description("Token for Doppler config validation."),
            )),
        )
        .map(vars::with_global_env)
        .add_job(PATH_CHECK, path_check())
        .add_job(CHECK, check())
        .add_job(DOPPLER_CONFIG, doppler_config())
        .add_job(GRAPHQL_SCHEMA_COMPAT, graphql_schema_compat())
}

/// Where the test job leaves the suite's JUnit reports, one per nextest run.
const NEXTEST_REPORTS: RuntimePath<'static> =
    xtask_paths::runtime_path!("/tmp/main-tests-reports/nextest");

/// Where `path-check` keeps the release `xtask_nextest_filter` binary (keyed by
/// its source trees and `Cargo.lock`) and the target dir that builds it.
const FILTER_CACHE_DIR: RuntimePath<'static> =
    xtask_paths::runtime_path!("/home/runner/.cache/macro-nextest-filter");

/// Decide whether the rest of the workflow runs and compute the nextest
/// filter. Deliberately light: no Nix, and a cached release binary for the filter.
/// The sccache step supplies only that cache's credentials; nothing compiles through
/// it here.
fn path_check() -> Job {
    path_check_against(None)
}

/// [`path_check`], against `base` instead of the pull request's base: with
/// none (`""`), everything runs.
pub(crate) fn path_check_against(base: Option<Expr<Str>>) -> Job {
    let cache_tag = match &base {
        Some(_) => vars::on_main_or(vars::MAIN_TESTS_CACHE_TAG, vars::CI_CACHE_TAG),
        None => vars::CI_CACHE_TAG.to_owned(),
    };
    path_check_against_with_cache(base, cache_tag)
}

/// [`path_check_against`] with an explicit Namespace cache tag expression,
/// allowing workflows without a `main_caches` input (such as `train_static`)
/// to bind directly to their own isolated cache volume.
pub(crate) fn path_check_against_with_cache(base: Option<Expr<Str>>, cache_tag: String) -> Job {
    let every = base.clone().map(|base| base.eq(""));
    let should_run = match &every {
        Some(every) => every.clone().or(FILTER.outputs.should_run.read().is_set()),
        None => FILTER.outputs.should_run.read().is_set(),
    };
    // PR merge commits need both parents for `git merge-base`; fetching the
    // entire repo (every branch) is not required. Against an older commit of
    // `main` the history reaches back to it, with blobs: the package selection
    // checks the older commit out when a manifest changed, and the checkout
    // keeps no credential to fetch a missing blob later.
    let checkout = match &base {
        Some(_) => steps::checkout_action(true, false),
        None => steps::checkout_action(false, false).fetch_depth(2),
    };
    let filter = match (&base, &every) {
        (Some(base), Some(every)) => paths_filter(SUITE_PATHS)
            .base(base.clone())
            .r#ref(github().sha())
            .step()
            .if_condition(!every.clone()),
        _ => paths_filter("").step(),
    };
    // A change to how `Main Tests` runs this suite runs all of it, so a broken
    // test command cannot pass by selecting nothing.
    let should_run = match &base {
        Some(_) => should_run.or(FILTER.outputs.suite_changed.read().is_set()),
        None => should_run,
    };
    let changed_files = match &base {
        Some(base) => compute_changed_files().add_env(("MAIN_TESTS_BASE", base.clone())),
        None => compute_changed_files().add_env(("GH_TOKEN", github().token())),
    };
    // `Main Tests` builds the selector from the tested tree rather than take a
    // build or cargo metadata from the remote cache pull requests write.
    let selector = match &base {
        Some(_) => {
            compute_nextest_filter().add_env(("SUITE_CHANGED", FILTER.outputs.suite_changed.read()))
        }
        None => compute_nextest_filter(),
    };
    let sccache = match &base {
        Some(_) => None,
        None => Some(steps::configure_namespace_sccache(vars::CI_SCCACHE_NAME)),
    };
    Job::default()
        .timeout_minutes(10u32)
        .runs_on(runners::Runner::Small.with_cache_tag(&cache_tag))
        .add_output(
            PATH_CHECK.outputs.should_run.name(),
            should_run.clone().then_else("true", "false"),
        )
        .add_output(
            PATH_CHECK.outputs.doppler_candidates.name(),
            FILTER.outputs.doppler_candidates.read(),
        )
        .add_output(
            PATH_CHECK.outputs.rpc_kms_interop.name(),
            FILTER.outputs.rpc_kms_interop.read(),
        )
        .add_output(
            PATH_CHECK.outputs.sqlx_core_pool.name(),
            FILTER.outputs.sqlx_core_pool.read(),
        )
        .add_output(
            PATH_CHECK.outputs.query_data.name(),
            FILTER.outputs.query_data.read(),
        )
        .add_output(
            PATH_CHECK.outputs.graphql_schema.name(),
            FILTER.outputs.graphql_schema.read(),
        )
        .add_output(
            PATH_CHECK.outputs.rust_packages.name(),
            NEXTEST_FILTER.outputs.rust_packages.read(),
        )
        .add_output(
            PATH_CHECK.outputs.skip_tests.name(),
            NEXTEST_FILTER.outputs.skip_tests.read(),
        )
        .add_step(checkout)
        .add_step(steps::setup_rust_light())
        .add_step(filter.id(FILTER.id()))
        .add_step(changed_files.if_condition(should_run.clone()))
        .add_step(
            steps::mount_nextest_filter_cache(FILTER_CACHE_DIR).if_condition(
                should_run
                    .clone()
                    .and(steps::trusted_namespace_sccache_context()),
            ),
        )
        .map(|job| match sccache {
            Some(step) => job.add_step(step),
            None => job,
        })
        .add_step(selector.if_condition(should_run))
}

/// Why a job that keeps its cargo `target` rebuilds every workspace crate
/// anyway (`CARGO_TARGET_REBUILD_ALL`, `scripts/cargo_target_reuse.ts`): sqlx
/// reads `.sqlx` data without telling cargo, so a kept unit can outlive the
/// data its queries need when the pull request removes it.
fn rebuild_all_reason() -> Expr<Str> {
    PATH_CHECK
        .outputs
        .query_data
        .read()
        .is_set()
        .then_else("the pull request changes query data", "")
}

/// Number of nextest partitions for the workspace test job. Running the whole
/// suite in one job hit the 45-minute timeout; sharding brings each leg under
/// ~15 minutes while reusing the shared remote sccache.
pub(crate) const RUST_TEST_SHARDS: u8 = 3;

/// fmt + unused dependencies + clippy.
fn check() -> Job {
    check_with_cache(vars::CI_CACHE_TAG, vars::CI_SCCACHE_NAME, true)
}

/// [`check`] with configurable cache tag/sccache and optional Nix seed, shared
/// with `train_static` so main's static lane never reads PR caches.
pub(crate) fn check_with_cache(cache_tag: &str, sccache: &str, seed_nix: bool) -> Job {
    steps::gated_job(&PATH_CHECK.outputs.should_run)
        .timeout_minutes(20u32)
        .runs_on(runners::Runner::Large.with_cache_tag(cache_tag))
        .add_env(("CARGO_TARGET_REBUILD_ALL", rebuild_all_reason()))
        .map(with_check_env)
        .add_step(steps::checkout(false, false))
        .add_step(steps::mount_cache_volume())
        .add_step(steps::reuse_cargo_target())
        .add_step(if seed_nix {
            steps::setup_nix_with_seed()
        } else {
            steps::setup_nix()
        })
        .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
        .add_step(steps::configure_namespace_sccache_named(
            sccache.to_string(),
        ))
        .add_step(steps::code_mode_assets())
        .add_step(cargo_fmt())
        .add_step(cargo_shear())
        .add_step(check_rpc_ownership())
        .add_step(
            Step::new("verify KMS certificates with Rust mTLS")
                .run(include_str!("scripts/check_rpc_kms_interop.sh"))
                .if_condition(PATH_CHECK.outputs.rpc_kms_interop.read().is_set()),
        )
        .add_step(
            Step::new("verify sqlx-core pool num_idle underflow regression")
                .run(include_str!("scripts/check_sqlx_core_pool.sh"))
                .if_condition(PATH_CHECK.outputs.sqlx_core_pool.read().is_set()),
        )
        .add_step(cargo_clippy())
        .add_step(steps::show_sccache_stats())
        .add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

/// The env the clippy-side jobs share, so their sccache keys stay identical.
fn with_check_env(job: Job) -> Job {
    job.add_env((
        "RUSTFLAGS",
        "-Dwarnings -Dclippy::disallowed_methods -C link-arg=-fuse-ld=mold",
    ))
    .add_env(("RUSTDOCFLAGS", "-Dwarnings"))
    .add_env(("SQLX_OFFLINE", "true"))
}

/// Live Doppler config-contract check for services whose config may have
/// changed. Runs beside `check`/`test` instead of inside `path-check`, where
/// computing the bin list compiled an xtask from scratch on every PR. A cheap
/// path filter gates it; the xtask then picks the exact binaries. Skipped on
/// fork pull requests and Dependabot pull requests, which get no
/// `DOPPLER_TOKEN`.
fn doppler_config() -> Job {
    steps::gated_job(&PATH_CHECK.outputs.should_run)
        .timeout_minutes(20u32)
        .cond(
            PATH_CHECK
                .outputs
                .should_run
                .read()
                .is_set()
                .and(PATH_CHECK.outputs.doppler_candidates.read().is_set())
                .and(steps::same_repository_context())
                .and(
                    github()
                        .event::<Str>("pull_request.user.login")
                        .ne("dependabot[bot]"),
                ),
        )
        .runs_on(runners::Runner::RustCi.with_cache_tag(vars::CI_CACHE_TAG))
        .add_env(("CARGO_TARGET_REBUILD_ALL", rebuild_all_reason()))
        .map(with_check_env)
        .add_step(steps::checkout_action(false, false).fetch_depth(2))
        // Before the dev shell: its LD_LIBRARY_PATH points the runner's
        // git-remote-https at Nix's glibc, which aborts `git fetch`.
        .add_step(compute_changed_files().add_env(("GH_TOKEN", github().token())))
        .add_step(steps::mount_cache_volume())
        .add_step(steps::reuse_cargo_target())
        .add_step(steps::setup_nix_with_seed())
        .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
        .add_step(steps::configure_namespace_sccache(vars::CI_SCCACHE_NAME))
        .add_step(steps::code_mode_assets())
        .add_step(compute_doppler_bins())
        .add_step(validate_doppler_configs())
        .add_step(steps::show_sccache_stats())
        .add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

/// Fails when `static_assets/schema.graphql` drops or narrows something
/// clients built against the base branch still send. The checkout is the PR
/// merge commit, so its first parent is the base branch tip.
fn graphql_schema_compat() -> Job {
    graphql_schema_compat_against(None)
}

/// [`graphql_schema_compat`], comparing against `base` (empty falls back to
/// `HEAD^1`) when called from `train_static` over a multi-commit batch on `main`.
pub(crate) fn graphql_schema_compat_against(base: Option<Expr<Str>>) -> Job {
    let checkout = match &base {
        Some(_) => steps::checkout_action(true, false).step(),
        None => steps::checkout_action(false, false).fetch_depth(2).step(),
    };
    let step = match base {
        Some(base) => Step::new("Check GraphQL schema compatibility")
            .run(r#"cargo run --locked --manifest-path tooling/xtask/Cargo.toml -- graphql-schema-compat --base "${BASE:-HEAD^1}""#)
            .add_env(("BASE", base)),
        None => Step::new("Check GraphQL schema compatibility").run(
            "cargo run --locked --manifest-path tooling/xtask/Cargo.toml -- graphql-schema-compat --base HEAD^1",
        ),
    };
    steps::gated_job(&PATH_CHECK.outputs.should_run)
        .timeout_minutes(15u32)
        .cond(
            PATH_CHECK
                .outputs
                .should_run
                .read()
                .is_set()
                .and(PATH_CHECK.outputs.graphql_schema.read().is_set()),
        )
        .runs_on(runners::Runner::Small.to_string())
        .add_step(checkout)
        .add_step(steps::setup_rust_light())
        .add_step(step)
}

/// cargo nextest against postgres + redis service containers. Skipped when
/// the path filter selected no Rust packages (Nix-only / unmapped files) or
/// when `skip_tests` is set (`.sqlx`-only diffs still clippy the snapshot).
/// Only `Main Tests` runs it. On `main` its volume, remote sccache and
/// code-mode assets are ones no pull request job writes, and it skips the Nix
/// seed they write, so a pull request cannot shape `main`'s verdict through a
/// cache.
pub(crate) fn test() -> Job {
    let first_shard = matrix::<Num>("shard").eq(1);
    steps::gated_job(&PATH_CHECK.outputs.should_run)
        .name(format!(
            "test ({}/{RUST_TEST_SHARDS})",
            matrix::<Num>("shard")
        ))
        .timeout_minutes(35u32)
        .cond(
            PATH_CHECK
                .outputs
                .should_run
                .read()
                .is_set()
                .and(PATH_CHECK.outputs.rust_packages.read().ne("none"))
                .and(PATH_CHECK.outputs.skip_tests.read().is_unset()),
        )
        .runs_on(runners::Runner::Large.with_cache_tag(&vars::on_main_or(
            vars::MAIN_TESTS_CACHE_TAG,
            vars::CI_CACHE_TAG,
        )))
        .strategy(
            Strategy::default()
                .fail_fast(false)
                .matrix(serde_json::json!({ "shard": (1..=RUST_TEST_SHARDS).collect::<Vec<_>>() })),
        )
        .add_env(("CARGO_TARGET_REBUILD_ALL", rebuild_all_reason()))
        .add_env(("RUST_PACKAGES", PATH_CHECK.outputs.rust_packages.read()))
        .add_env(("NEXTEST_TEST_THREADS", vars::NEXTEST_TEST_THREADS))
        // The default profile, plus a JUnit report (`.config/nextest.toml`).
        .add_env(("NEXTEST_PROFILE", "ci"))
        .add_env(("REDIS_URI", "redis://127.0.0.1:6379"))
        .map(with_test_compile_env)
        // The default 10-minute idle timeout can stop the server during long
        // link or test phases, which resets the stats reported at the end.
        .add_env(("SCCACHE_IDLE_TIMEOUT", "0"))
        .add_service("postgres", postgres_service())
        .add_service("redis", redis_service())
        .add_step(steps::checkout(false, false))
        .add_step(
            steps::start_opensearch()
                .if_condition(first_shard.clone().and(runs_opensearch_tests())),
        )
        .add_step(steps::mount_cache_volume())
        .add_step(steps::reuse_cargo_target())
        .add_step(clear_junit_report())
        .add_step(steps::setup_nix())
        .add_step(steps::setup_dev_shell().timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES))
        .add_step(steps::configure_namespace_sccache_named(vars::on_main_or(
            vars::MAIN_TESTS_CACHE_TAG,
            vars::CI_SCCACHE_NAME,
        )))
        .add_step(steps::start_sccache_server())
        .add_step(
            steps::code_mode_assets()
                .add_env(("CODE_MODE_ASSETS_LOCAL", vars::on_main_or("true", ""))),
        )
        .add_step(configure_postgres())
        .add_step(prepare_tests())
        .add_step(run_tests().id(NEXTEST.id()).add_env((
            "NEXTEST_PARTITION",
            format!("count:{}/{RUST_TEST_SHARDS}", matrix::<Num>("shard")),
        )))
        .add_step(keep_junit_report("nextest"))
        .add_step(setup_execution_runtime().id(DENO_SETUP.id()))
        .add_step(test_execution_runtime().id("deno"))
        .add_step(keep_junit_report("deno"))
        .add_step(
            steps::create_search_indices()
                .id(OPENSEARCH_SETUP.id())
                .if_condition(after_the_workspace_run(
                    first_shard.and(runs_opensearch_tests()),
                )),
        )
        .add_step(test_content_search().id("opensearch"))
        .add_step(keep_junit_report("opensearch"))
        .add_step(
            steps::upload_artifact(
                &format!("main-tests-report-cloud-storage-{}", matrix::<Num>("shard")),
                NEXTEST_REPORTS,
            )
            .add_with(("if-no-files-found", "ignore"))
            .add_with(("retention-days", 7))
            .if_condition(always()),
        )
        .add_step(steps::show_sccache_stats())
        .add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

/// The workspace nextest run.
const NEXTEST: StepHandle<()> = StepHandle::new("nextest", ());

/// The Deno runtime's install, before the Deno run.
const DENO_SETUP: StepHandle<()> = StepHandle::new("deno_setup", ());

/// The search indices' creation, before the content search run.
const OPENSEARCH_SETUP: StepHandle<()> = StepHandle::new("opensearch_setup", ());

/// The Deno and content search runs start with their own setup step, which
/// goes on when the workspace run fails, so its failures don't hide theirs;
/// not when it never started, since the setup they share failed.
fn after_the_workspace_run(selected: Expr<Bool>) -> Expr<Bool> {
    (!cancelled())
        .and(NEXTEST.outcome().ne("skipped"))
        .and(selected)
}

/// A run whose setup step (`setup`) succeeded; one that failed or was skipped
/// leaves nothing to test.
fn after_its_setup(setup: StepHandle<()>) -> Expr<Bool> {
    (!cancelled()).and(setup.outcome().eq("success"))
}

/// Where nextest writes the `ci` profile's JUnit report, on the persistent
/// target volume.
const NEXTEST_JUNIT: &str = "target/nextest/ci/junit.xml";

/// Remove a report an earlier job left on the volume as soon as the volume
/// is mounted, so a run that fails before nextest writes one uploads nothing
/// rather than a stale report.
fn clear_junit_report() -> Step<Run> {
    Step::new("Clear the last JUnit report")
        .run(r#"rm -f "$NEXTEST_JUNIT""#)
        .add_env(("NEXTEST_JUNIT", NEXTEST_JUNIT))
}

/// Move the report the nextest run with step id `name` wrote to
/// `<name>.xml`, before the next run (Deno, OpenSearch) writes its own in the
/// same place, for the alert and the main guard to name the tests that
/// failed. Only once that run ran, so a skipped run never takes another
/// run's report; one that did not get to write one leaves nothing.
fn keep_junit_report(name: &str) -> Step<Run> {
    Step::new(format!("Keep the {name} JUnit report"))
        .run(indoc::indoc! {r#"
            if [ -f "$NEXTEST_JUNIT" ]; then
              mkdir -p "$NEXTEST_REPORTS"
              mv "$NEXTEST_JUNIT" "$NEXTEST_REPORTS/$REPORT.xml"
            fi
        "#})
        .add_env(("NEXTEST_JUNIT", NEXTEST_JUNIT))
        .add_env(("NEXTEST_REPORTS", NEXTEST_REPORTS.as_str()))
        .add_env(("REPORT", name))
        .if_condition(always().and(steps_context(name).outcome().ne("skipped")))
}

/// The selections that include `opensearch_client`, whose content search
/// test needs an OpenSearch with the search indices.
fn runs_opensearch_tests() -> Expr<Bool> {
    env("RUST_PACKAGES")
        .eq("all")
        .or(env("RUST_PACKAGES").contains("opensearch_client"))
}

/// Run content search against a real OpenSearch and compare what it returns
/// with what its matching rules select (`crates/clients/vendors/opensearch_client/tests/content_search/`).
fn test_content_search() -> Step<Run> {
    Step::new("Test content search against OpenSearch")
        .run(include_str!("scripts/run_tests.sh"))
        .add_env(("NEXTEST_RUN_OPENSEARCH_TESTS", "true"))
        .add_env(("SEARCH_TEST_OPENSEARCH_URL", steps::SEARCH_OPENSEARCH_URL))
        .if_condition(after_its_setup(OPENSEARCH_SETUP))
}

/// The env the jobs that compile for `test` share, so their sccache keys stay
/// identical.
pub(crate) fn with_test_compile_env(job: Job) -> Job {
    // Debug info is most of what test builds write and link. Panic locations
    // don't depend on it; only backtrace frames lose their file and line.
    job.add_env(("CARGO_PROFILE_DEV_DEBUG", "0"))
        .add_env(("CARGO_PROFILE_TEST_DEBUG", "0"))
        .add_env(("RUSTFLAGS", "-Dwarnings -C link-arg=-fuse-ld=mold"))
}

/// Whether the selected packages run code through the pinned Deno runtime.
fn tests_execution_runtime() -> Expr<Bool> {
    let rust_packages = || env("RUST_PACKAGES");
    rust_packages()
        .eq("all")
        .or(rust_packages().contains("code_execution"))
        .or(rust_packages().contains("agent_code_mode"))
        .or(rust_packages().contains("agent_harness_service"))
        // Holds every_documented_example_type_checks, agent_code_mode's
        // documented examples run under Deno.
        .or(rust_packages().contains("backend_integration_tests"))
}

/// Install the same pinned runtime shipped in the agent harness container.
/// Runs on shard 1 only so Deno tests execute once across the sharded matrix.
fn setup_execution_runtime() -> Step<gh_workflow::Use> {
    DenolandSetupDeno::new("Set up code execution runtime")
        .deno_version("2.9.6")
        .step()
        .if_condition(after_the_workspace_run(
            matrix::<Num>("shard").eq(1).and(tests_execution_runtime()),
        ))
}

/// Exercise the real permission boundary, authenticated SDK execution, and
/// routine code (the step contract, starters and examples) against the SDK
/// in CI.
fn test_execution_runtime() -> Step<Run> {
    Step::new("Test Deno sandbox and authenticated SDK execution")
        .run(include_str!("scripts/run_tests.sh"))
        .add_env(("NEXTEST_RUN_DENO_TESTS", "true"))
        .if_condition(after_its_setup(DENO_SETUP))
}

// --- workflow-specific steps -------------------------------------------------

/// The `suite_changed` filter: the files that decide how `Main Tests` or the
/// Rust train lane runs this suite.
const SUITE_PATHS: &str = "suite_changed:\n  - '.github/workflows/main_tests.yml'\n  - '.github/workflows/train_rust.yml'\n  - '.github/workflows/cloud_storage_tests.yml'\n  - '.github/actions/**'\n  - 'tooling/xtask/crates/xtask_workflows/**'\n";

/// Detect whether cloud-storage-relevant paths changed, and whether any
/// change could affect a service's Doppler config contract (a superset of
/// what `xtask doppler-bins` checks, so the gate never hides a bin), plus
/// `extra`.
fn paths_filter(extra: &str) -> DornyPathsFilter {
    DornyPathsFilter::new("Filter changed paths", format!("{FILTERS}{extra}"))
}

/// [`paths_filter`]'s filters.
const FILTERS: &str = indoc::indoc! {r#"
                should_run:
                  - 'Cargo.toml'
                  - 'Cargo.lock'
                  - 'Cross.toml'
                  - 'clippy.toml'
                  - 'deny.toml'
                  - 'rust-toolchain.toml'
                  - '.cargo/**'
                  - '.config/**'
                  - '.sqlx/**'
                  - 'crates/**'
                  - 'services/**'
                  - 'vendor/chrono-tz/**'
                  - 'vendor/sqlx-core/**'
                  - 'vendor/sqlx-postgres/**'
                  - 'vendor/utoipa-swagger-ui/**'
                  - 'tooling/xtask/**'
                  - 'static_assets/**'
                  - 'nix/**'
                  - 'nix-support/node_modules*'
                  - 'flake.nix'
                  - 'flake.lock'
                  - 'bun.lock'
                  - 'packages/sdk/**'
                  - 'packages/sdk-docs/**'
                  - 'packages/code-mode-sdk/**'
                  - '.github/actions/setup-nix/**'
                  - '.github/actions/setup-nix-dev-shell/**'
                  - '.github/actions/teardown-nix/**'
                  - '.github/actions/setup-sccache/**'
                  - 'infra/stacks/internal-pki/**'
                  - '.github/services-config.json'
                  - .github/workflows/code_check_cloud_storage.yml
                doppler_candidates:
                  - 'infra/stacks/internal-pki/**'
                  - '.github/services-config.json'
                  - '**/src/**/config.rs'
                  - 'Cargo.lock'
                  - '**/src/config.rs'
                  - '**/src/doppler_config.rs'
                  - '**/Cargo.toml'
                  - 'tooling/xtask/crates/xtask_doppler_bins/**'
                  - .github/workflows/code_check_cloud_storage.yml
                rpc_kms_interop:
                  - 'crates/platform/http/macro_rpc/**'
                  - 'infra/stacks/internal-pki/**'
                  - 'tooling/xtask/crates/xtask_workflows/src/workflows/scripts/check_rpc_kms_interop.sh'
                sqlx_core_pool:
                  - 'vendor/sqlx-core/**'
                  - 'crates/platform/db/readonly_pool/**'
                  - 'Cargo.toml'
                  - 'Cargo.lock'
                  - 'tooling/xtask/crates/xtask_workflows/src/workflows/scripts/check_sqlx_core_pool.sh'
                graphql_schema:
                  - 'static_assets/schema.graphql'
                  - 'tooling/xtask/crates/xtask_graphql_schema_compat/**'
                  - .github/workflows/code_check_cloud_storage.yml
                query_data:
                  - '**/.sqlx/**'
            "#};

/// Compute the changed-file set and write it to `/tmp/changed-files`. Stacked
/// PRs whose merge commit sits on another branch get their history deepened
/// until it reaches the base branch. If no merge-base turns up, we leave the
/// list empty, which makes downstream steps fall back to "everything": run all
/// tests, validate no Doppler bins. A pull request's run fetches the base
/// branch, which needs `GH_TOKEN`.
fn compute_changed_files() -> Step<Run> {
    Step::new("compute changed files")
        .run(include_str!("scripts/compute_changed_files.sh"))
        .shell("bash")
}

/// Determine which services' Doppler config-validation binaries are affected by
/// the changed files, via the `xtask doppler-bins` subcommand.
fn compute_doppler_bins() -> Step<Run> {
    Step::new("compute affected Doppler config bins")
        .run(include_str!("scripts/compute_doppler_bins.sh"))
        .id(DOPPLER_BINS.id())
        .shell("bash")
}

/// Compute the cargo-nextest / clippy package set from the changed files, via
/// the `xtask nextest-filter` subcommand.
/// Toolchain and cargo config changes short-circuit to the full suite; root
/// `Cargo.toml` edits run the full suite unless they only touch workspace
/// members or dependencies; unmapped files (a top-level JSON, a Nix shell
/// tweak) select no packages.
fn compute_nextest_filter() -> Step<Run> {
    Step::new("compute nextest package filter")
        .run(include_str!("scripts/compute_nextest_filter.sh"))
        .id(NEXTEST_FILTER.id())
        .add_env(("FILTER_CACHE_DIR", FILTER_CACHE_DIR.as_str()))
        .shell("bash")
}

/// Validate internal RPC credentials and then run the affected service config
/// binaries. Namespace's remote sccache needs no AWS credentials.
fn validate_doppler_configs() -> Step<Run> {
    Step::new("validate Doppler configs")
        .run(include_str!("scripts/validate_doppler_configs.sh"))
        .add_env((
            "DOPPLER_CONFIG_BINS",
            DOPPLER_BINS.outputs.doppler_config_bins.read(),
        ))
        .add_env(("DOPPLER_TOKEN", vars::DOPPLER_TOKEN))
}

/// `cargo fmt --check`.
fn cargo_fmt() -> Step<Run> {
    Step::new("fmt").run("cargo fmt --check")
}

/// `cargo shear`: rejects unused dependencies from the sources alone, without
/// compiling. A dependency needed only for a side effect goes in its
/// manifest's `[package.metadata.cargo-shear] ignored`.
fn cargo_shear() -> Step<Run> {
    Step::new("unused dependencies").run("cargo shear --format github")
}

/// Offline internal RPC certificate ownership check: verifies that every active
/// deployed binary referencing `InternalRpcCredentials` or transitively
/// depending on an internal `*_rpc` crate is declared under `internal_rpc` in
/// `.github/services-config.json`. Runs without `DOPPLER_TOKEN`, including on
/// fork pull requests.
fn check_rpc_ownership() -> Step<Run> {
    Step::new("check internal RPC certificate ownership").run(
        "cargo run --locked --manifest-path tooling/xtask/Cargo.toml -- doppler-bins --check-rpc-ownership",
    )
}

/// `cargo clippy`, scoped to the same package set as nextest.
fn cargo_clippy() -> Step<Run> {
    Step::new("clippy")
        .run(include_str!("scripts/cargo_clippy.sh"))
        .add_env(("RUST_PACKAGES", PATH_CHECK.outputs.rust_packages.read()))
}

/// Match production's PostgreSQL major version so CI rejects incompatible migrations.
///
/// Its data lives in shared memory because `#[sqlx::test]` creates and drops a
/// database per test, and those file operations are what limit the test run on
/// the runner's disk. A bind mount, not `--tmpfs`: `configure_postgres` restarts
/// the container, and a restart empties a `--tmpfs` mount.
pub(crate) fn postgres_service() -> Container {
    Container::default()
        .image("pgvector/pgvector:pg14")
        .env(
            Env::new("POSTGRES_USER", "user")
                .add("POSTGRES_PASSWORD", "password")
                .add("POSTGRES_DB", "macrodb"),
        )
        .ports(vec![Port::Name("5432:5432".to_string())])
        .options(
            "--health-cmd pg_isready --health-interval 1s --health-start-period 30s \
             --health-timeout 5s --health-retries 5 --shm-size 1g \
             -v /dev/shm/pgdata:/var/lib/postgresql/data",
        )
}

/// redis service container.
pub(crate) fn redis_service() -> Container {
    Container::default()
        .image("redis:7")
        .ports(vec![Port::Name("6379:6379".to_string())])
        .options(
            "--health-cmd \"redis-cli ping\" --health-interval 1s --health-start-period 30s \
             --health-timeout 5s --health-retries 5",
        )
}

/// Tune the postgres service container for fast concurrent tests.
pub(crate) fn configure_postgres() -> Step<Run> {
    Step::new("configure postgres for concurrent tests")
        .run(include_str!("scripts/configure_postgres.sh"))
}

/// Set up test env files and databases. The pre-migrated template1 spares each
/// `#[sqlx::test]` database from replaying every migration. Between them,
/// [`DATE_LIVE_QUERY_CRATES`].
pub(crate) fn prepare_tests() -> Step<Run> {
    Step::new("prepare tests").run(format!(
        "just setup_test_envs\n{DATE_LIVE_QUERY_CRATES}\njust initialize_dbs\njust setup_test_template"
    ))
}

/// A crate whose `.env` gives sqlx the test database checks its queries
/// against that schema when it compiles, which cargo doesn't track: a kept unit
/// was checked against the schema of whichever run built it, or against `.sqlx`
/// data when an offline job did. Dating these crates' files now rebuilds them,
/// and their dependents, against this run's migrations. The reuse record keeps
/// its times, so other jobs still reuse what this job builds.
const DATE_LIVE_QUERY_CRATES: &str = r#"dated=0
while IFS= read -r -d '' env; do
  if grep -q '^DATABASE_URL=' "$env"; then
    git ls-files -z -- "$(dirname "$env")" | xargs -0 -r touch -c -h
    dated=$((dated + 1))
  fi
done < <(find crates services -name .env -not -path '*/node_modules/*' -print0)
echo "Rebuilding the $dated crates that check queries against the test database"
[ "$dated" -gt 0 ]"#;

/// Run the test suite (no AWS credentials; sccache uses Namespace's remote cache).
fn run_tests() -> Step<Run> {
    Step::new("run tests").run(include_str!("scripts/run_tests.sh"))
}
