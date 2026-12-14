//! `Web App Pr Checks` — frontend and mobile PR checks.
//! Generated into `web-app-check-main.yml`.
//!
//! The web test suites (Vitest, functional and browser tests) are built here
//! but are not PR checks: `web_app_tests` runs them for `main_tests` after a
//! push to `main`, over the changes since `main` last passed. A pull request
//! runs only the Vitest files its change can break (`test_changed`).

use gh_workflow::expr::typed::{
    Bool, Expr, Flag, JobHandle, JobOutput, Num, StepHandle, StepOutput, Str, always, cancelled,
    failure, github, input, matrix,
};
use gh_workflow::{
    Event, Job, Run, Step, Strategy, Use, Workflow, WorkflowCall, WorkflowCallSecret, ZizmorRule,
};

use crate::workflows::actions::{
    ActionsCacheRestore, ActionsCacheSave, ActionsCheckout, DornyPathsFilter,
};
use crate::workflows::{runners, steps, vars};

mod android_native_check;
mod ios_native_check;
#[cfg(test)]
mod test;

/// Frontend-only jobs share one small Namespace profile with a dedicated cache
/// tag, so their Nix/Bun state lives on its own volume.
fn web_runner() -> runners::RunnerLabel {
    runners::Runner::Small.with_cache_tag(vars::WEB_CI_CACHE_TAG)
}

/// The mid-size (16x32) profile on the web CI cache volume and remote sccache,
/// for the jobs that scale with cores: the generated-code job compiles the
/// schema binaries (on its own cache tag), the app build (`web_preview`)
/// compiles the browser wasm packages and runs Vite, typechecking runs the TS 7
/// compiler, and vitest runs about 1.9x faster on 16 cores than on the small
/// profile's 8.
pub(crate) fn mid_web_runner() -> runners::RunnerLabel {
    runners::Runner::Mid.with_cache_tag(vars::WEB_CI_CACHE_TAG)
}

/// [`mid_web_runner`] for the suites `Main Tests` runs ([`test`],
/// [`functional`], [`browser`]): on `main`, a volume no pull request job
/// writes, so a pull request cannot leave `node_modules`, wasm packages or
/// Vitest's module cache there for `main`'s verdict. A run by hand on another
/// branch uses the pull requests' volume ([`vars::on_main_or`]). They also skip the HTTP caches pull
/// requests write (the Nix seed, the wasm package cache).
pub(crate) fn main_web_runner() -> runners::RunnerLabel {
    runners::Runner::Mid.with_cache_tag(&vars::on_main_or(
        vars::MAIN_TESTS_WEB_CACHE_TAG,
        vars::WEB_CI_CACHE_TAG,
    ))
}

/// [`main_web_runner`] for the E2E suites (`functional`, `browser`,
/// `pptx-browser`): isolates the E2E train lane onto its own Namespace cache
/// volume (`train-e2e`) so Playwright and WASM builds never clobber the web
/// unit-test volume.
pub(crate) fn main_e2e_runner() -> runners::RunnerLabel {
    let main_tag = input::<Bool>(super::web_app_tests::E2E_ONLY)
        .then_else(vars::TRAIN_E2E_CACHE_TAG, vars::MAIN_TESTS_WEB_CACHE_TAG);
    let tag = input::<Str>(vars::MAIN_CACHES_INPUT)
        .eq("true")
        .then_else(main_tag, vars::WEB_CI_CACHE_TAG)
        .to_string();
    runners::Runner::Mid.with_cache_tag(&tag)
}

/// The remote sccache of the suites `Main Tests` runs: on `main`, one no
/// pull request job writes.
fn main_web_sccache() -> Step<Run> {
    steps::configure_namespace_sccache_named(vars::on_main_or(
        vars::MAIN_TESTS_WEB_CACHE_TAG,
        vars::WEB_SCCACHE_NAME,
    ))
}

pub(crate) struct PathCheckOutputs {
    /// Whether the web checks should run at all.
    pub(crate) should_run: JobOutput<Flag>,
    /// Whether the change can alter generated code.
    pub(crate) codegen_changed: JobOutput<Flag>,
    /// Whether the checks that build no wasm (Typecheck, Biome) should run.
    pub(crate) static_should_run: JobOutput<Flag>,
    /// Whether the interface language browser tests' surfaces changed.
    pub(crate) i18n_changed: JobOutput<Flag>,
    /// Whether the database grid browser tests' surfaces changed.
    pub(crate) database_grid_changed: JobOutput<Flag>,
    /// Whether the comment card browser tests' surfaces changed.
    pub(crate) comments_changed: JobOutput<Flag>,
    /// Whether the desktop local runtime setup browser tests' surfaces changed.
    pub(crate) local_runtime_changed: JobOutput<Flag>,
    /// Whether the presentation editor browser tests' inputs changed.
    pub(crate) pptx_changed: JobOutput<Flag>,
}

pub(crate) const PATH_CHECK: JobHandle<PathCheckOutputs> = JobHandle::new(
    "path-check",
    PathCheckOutputs {
        should_run: JobOutput::new("path-check", "should_run"),
        codegen_changed: JobOutput::new("path-check", "codegen_changed"),
        static_should_run: JobOutput::new("path-check", "static_should_run"),
        i18n_changed: JobOutput::new("path-check", "i18n_changed"),
        database_grid_changed: JobOutput::new("path-check", "database_grid_changed"),
        comments_changed: JobOutput::new("path-check", "comments_changed"),
        local_runtime_changed: JobOutput::new("path-check", "local_runtime_changed"),
        pptx_changed: JobOutput::new("path-check", "pptx_changed"),
    },
);

const TYPESCRIPT: JobHandle<()> = JobHandle::new("typescript", ());
const GENERATED_CODE: JobHandle<()> = JobHandle::new("generated-code", ());
const BIOME_CHECK: JobHandle<()> = JobHandle::new("biome-check", ());
pub(crate) const TEST: JobHandle<()> = JobHandle::new("test", ());
const TEST_CHANGED: JobHandle<()> = JobHandle::new("test-changed", ());
pub(crate) const FUNCTIONAL: JobHandle<()> = JobHandle::new("functional", ());
pub(crate) const BROWSER: JobHandle<()> = JobHandle::new("browser", ());
pub(crate) const PPTX_BROWSER: JobHandle<()> = JobHandle::new("pptx-browser", ());

pub(crate) struct FilterOutputs {
    /// The `should_run` filter's match.
    pub(crate) should_run: StepOutput<Flag>,
    /// The `static_should_run` filter's match.
    pub(crate) static_should_run: StepOutput<Flag>,
    /// The `codegen_inputs` filter's match.
    pub(crate) codegen_inputs: StepOutput<Flag>,
    /// The `i18n_changed` filter's match.
    pub(crate) i18n_changed: StepOutput<Flag>,
    /// The `database_grid_changed` filter's match.
    pub(crate) database_grid_changed: StepOutput<Flag>,
    /// The `comments_changed` filter's match.
    pub(crate) comments_changed: StepOutput<Flag>,
    /// The `local_runtime_changed` filter's match.
    pub(crate) local_runtime_changed: StepOutput<Flag>,
    /// The `pptx_changed` filter's match.
    pub(crate) pptx_changed: StepOutput<Flag>,
    /// The `suite_changed` filter's match: against a base commit only, the
    /// test workflows, their generator or a composite action changed, so every
    /// suite runs.
    pub(crate) suite_changed: StepOutput<Flag>,
}

pub(crate) const FILTER: StepHandle<FilterOutputs> = StepHandle::new(
    "filter",
    FilterOutputs {
        should_run: StepOutput::new("filter", "should_run"),
        static_should_run: StepOutput::new("filter", "static_should_run"),
        codegen_inputs: StepOutput::new("filter", "codegen_inputs"),
        i18n_changed: StepOutput::new("filter", "i18n_changed"),
        database_grid_changed: StepOutput::new("filter", "database_grid_changed"),
        comments_changed: StepOutput::new("filter", "comments_changed"),
        local_runtime_changed: StepOutput::new("filter", "local_runtime_changed"),
        pptx_changed: StepOutput::new("filter", "pptx_changed"),
        suite_changed: StepOutput::new("filter", "suite_changed"),
    },
);

pub(crate) struct CodegenOutputs {
    /// [`detect_schema_changes`]'s verdict.
    pub(crate) codegen_changed: StepOutput<Flag>,
}

pub(crate) const CODEGEN: StepHandle<CodegenOutputs> = StepHandle::new(
    "codegen",
    CodegenOutputs {
        codegen_changed: StepOutput::new("codegen", "codegen_changed"),
    },
);

/// Build the workflow.
pub fn web_app_check_main() -> Workflow {
    Workflow::new("Web App Pr Checks")
        .on(
            Event::default().workflow_call(WorkflowCall::default().add_secret(
                vars::IOS_RELEASE_DOPPLER_TOKEN.0,
                WorkflowCallSecret::default().description("Token for the iOS App Store check."),
            )),
        )
        .add_job(PATH_CHECK, path_check())
        .add_job(android_native_check::JOB, android_native_check())
        .add_job(TYPESCRIPT, typescript())
        .add_job(GENERATED_CODE, generated_code())
        .add_job(BIOME_CHECK, biome_check())
        .add_job(TEST_CHANGED, test_changed())
        .add_job(ios_native_check::JOB, ios_native_check::job())
}

/// Vitest shards. Split six ways on PRs, a shard took about 2 minutes at p50
/// and 8 at p99, most of it setup; on `main` three keep a run well inside its
/// time limit with half the runner start-ups.
pub(crate) const TEST_SHARDS: u8 = 3;

/// Functional browser test shards. Sharding two ways keeps each runner well
/// inside its timeout even when a fresh cache volume compiles wasm packages.
pub(crate) const FUNCTIONAL_TEST_SHARDS: u8 = 2;

/// Presentation browser test shards. Running 230+ PPTX browser tests with one
/// Playwright worker exceeded 25m at 2 shards; four shards keep each shard
/// under ~10m.
pub(crate) const PPTX_TEST_SHARDS: u8 = 4;

/// Where each Vitest shard writes its JUnit report.
const VITEST_JUNIT: xtask_paths::RuntimePath<'static> =
    xtask_paths::runtime_path!("/tmp/main-tests-reports/vitest.xml");

/// Directory where Playwright suites write per-suite JUnit XML reports.
const PLAYWRIGHT_JUNIT_DIR: xtask_paths::RuntimePath<'static> =
    xtask_paths::runtime_path!("/tmp/main-tests-reports");

/// Always runs, on frontend- and backend-only PRs too, so `CI gate` sees the
/// native check pass rather than skip.
fn android_native_check() -> Job {
    android_native_check::job()
}

fn path_check() -> Job {
    Job::default()
        .timeout_minutes(10u32)
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .add_output(
            PATH_CHECK.outputs.should_run.name(),
            FILTER.outputs.should_run.read(),
        )
        .add_output(
            PATH_CHECK.outputs.codegen_changed.name(),
            CODEGEN.outputs.codegen_changed.read(),
        )
        .add_output(
            PATH_CHECK.outputs.static_should_run.name(),
            FILTER.outputs.static_should_run.read(),
        )
        .add_step(path_check_checkout())
        .add_step(paths_filter())
        .add_step(detect_schema_changes())
}

/// TypeScript checks against the committed generated code. Whether that code
/// is fresh is [`generated_code`]'s job, so a Rust-only change does not start
/// this one.
fn typescript() -> Job {
    typecheck_job(false)
        .add_needs(PATH_CHECK)
        .cond(PATH_CHECK.outputs.static_should_run.read().is_set())
}

/// Shared Typecheck job: `main` uses the isolated static-web cache volume and
/// skips PR-writable Nix seeds.
pub(crate) fn typecheck_job(main: bool) -> Job {
    let profile = if main {
        runners::Runner::Mid.with_cache_tag(vars::TRAIN_STATIC_WEB_CACHE_TAG)
    } else {
        mid_web_runner()
    };
    Job::default()
        .name("Typecheck")
        .timeout_minutes(15u32)
        .runs_on(profile)
        // Entity icon permanence checks compare every committed name list.
        .add_step(checkout("Checkout Repo", true))
        .add_step(steps::prepare_blobless_checkout())
        .add_step(if main {
            steps::mount_web_cache_volume(false)
        } else {
            steps::mount_web_check_cache_volume(false)
        })
        .add_step(if main {
            steps::setup_nix()
        } else {
            steps::setup_nix_with_seed()
        })
        .add_step(steps::setup_reqs_web("Setup Prereqs", false))
        .add_step(
            Step::new("Install SDK Documentation Dependencies")
                .run("bun install --frozen-lockfile")
                .working_directory(xtask_paths::repo_dir!("packages/sdk")),
        )
        // The agent runtime imports the SDK by its package exports, which
        // point at `dist/`.
        .add_step(
            Step::new("Build SDK")
                .run("bun run build")
                .working_directory(xtask_paths::repo_dir!("packages/sdk")),
        )
        .add_step(typecheck_in_parallel())
        .add_step(run_captcha_vision_lab_gate())
        .add_step(steps::teardown_nix())
}

/// Full-`apps/web` TypeScript and type-aware oxlint checks, each
/// `(name, directory, command)`. Each loads the entire web program (12,900+
/// files) into Go's `typescript-go` / `tsgolint` type checker, so running them
/// alongside each other and 14 other checks on a 32 GiB Mid runner spiked RSS
/// past the limit and OOM-killed `tsgolint` (`SIGKILL`). Running them one at a
/// time in a dedicated sequential lane keeps total wall time unchanged (they
/// finish well before `Check Teammate`) while keeping peak memory bounded.
const HEAVY_TYPECHECKS: [(&str, &str, &str); 3] = [
    // `type-check` runs the native TypeScript 7 compiler.
    ("Check Types", "apps/web", "bun run type-check"),
    // Type-aware oxlint over all of `apps/web`; `no-floating-promises` is an
    // error and needs type information to run at all.
    (
        "Check Floating Promises",
        ".",
        "bun run lint:oxlint --quiet",
    ),
    (
        "Check Functional Test Types",
        "apps/web",
        "bun run type-check:functional",
    ),
];

/// Package and worker checks, each `(name, directory, command)`. Ordered with
/// the longest check (`Check Teammate`) first so it starts immediately and
/// never waits behind shorter checks in the bounded pool. The SDK is built
/// first, for the agent runtime.
const PACKAGE_TYPECHECKS: [(&str, &str, &str); 14] = [
    // The teammate package's own lockfile is what an agent's image installs from.
    (
        "Check Teammate",
        "packages/teammate",
        "bun run check && ../../tooling/scripts/starter-agent-lock.sh --check",
    ),
    // The template resolves @macro-inc/teammate as a workspace package.
    (
        "Check Starter Agent",
        "packages/starter-agent",
        "bun run check",
    ),
    (
        "Check Agent Runtime",
        "packages/muppet",
        "bun run typecheck && bun run test",
    ),
    (
        "Boot Lexical Service Bundle",
        "services/lexical_service",
        "bun run smoke:bundle",
    ),
    (
        "Check Collaboration Package Types",
        "packages/collaboration",
        "bun run type-check",
    ),
    (
        "Check Observability Package",
        "packages/observability",
        "bun run type-check && bun run test",
    ),
    (
        "Check Agent Portrait Package",
        "packages/agent-portrait",
        "bun run test",
    ),
    (
        "Check Lexical Service Types",
        "services/lexical_service",
        "bun run check",
    ),
    (
        "Test Lexical Service Endpoints",
        "services/lexical_service",
        "bun test src",
    ),
    (
        "Check SDK Documentation",
        "packages/sdk-docs",
        "bun run type-check && bun run test",
    ),
    (
        "Check Editing Worker",
        "services/ai_editing_service",
        "bun run type-check",
    ),
    (
        "Check Code Mode SDK",
        "packages/code-mode-sdk",
        "bun run type-check && bun run test",
    ),
    (
        "Check SDK MCP Tools",
        "packages/sdk-mcp",
        "bun run type-check && bun run test",
    ),
    (
        "Check MCP ChatGPT Worker",
        "services/mcp_chatgpt_service",
        "bun run type-check && bun run test",
    ),
];

/// Maximum number of [`PACKAGE_TYPECHECKS`] that run at once alongside the
/// single sequential [`HEAVY_TYPECHECKS`] lane on the 32 GiB Mid runner.
const MAX_PARALLEL_PACKAGE_TYPECHECKS: usize = 4;

/// Runs [`HEAVY_TYPECHECKS`] sequentially in one lane (with `GOMEMLIMIT=16GiB`)
/// while running [`PACKAGE_TYPECHECKS`] in a bounded worker pool. Each check's
/// output is printed as its own group once all finish, every failure is
/// annotated by name, and the step fails if any check does.
fn typecheck_in_parallel() -> Step<Run> {
    Step::new("Run checks").run(typecheck_script(
        &HEAVY_TYPECHECKS,
        &PACKAGE_TYPECHECKS,
        MAX_PARALLEL_PACKAGE_TYPECHECKS,
    ))
}

fn typecheck_script(
    heavy_checks: &[(&str, &str, &str)],
    package_checks: &[(&str, &str, &str)],
    max_parallel: usize,
) -> String {
    assert!(max_parallel >= 1, "max_parallel must be at least 1");
    let mut script = String::from(indoc::indoc! {r#"
        set -uo pipefail
        logs="$RUNNER_TEMP/typecheck"
        mkdir -p "$logs"
        heavy_names=()
        heavy_dirs=()
        heavy_cmds=()
        heavy_check() {
          heavy_names+=("$1")
          heavy_dirs+=("$2")
          heavy_cmds+=("$3")
        }
    "#});
    for (name, directory, command) in heavy_checks {
        script.push_str(&format!("heavy_check '{name}' '{directory}' '{command}'\n"));
    }
    let slots: String = (1..=max_parallel)
        .map(|slot| slot.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    script.push_str(&format!(
        indoc::indoc! {r#"
            heavy_pid=""
            if [ "${{#heavy_names[@]}}" -gt 0 ]; then
              (
                export GOMEMLIMIT=16GiB
                for index in "${{!heavy_names[@]}}"; do
                  status=0
                  ( cd "${{heavy_dirs[$index]}}" && eval "${{heavy_cmds[$index]}}" ) > "$logs/heavy-$index.log" 2>&1 || status=$?
                  printf '%s\n' "$status" > "$logs/heavy-$index.status"
                done
              ) &
              heavy_pid="$!"
            fi
            fifo="$logs/slots"
            rm -f "$fifo"
            mkfifo "$fifo"
            exec 3<>"$fifo"
            rm -f "$fifo"
            for _ in {slots}; do
              printf '\n' >&3
            done
            names=()
            pids=()
            check() {{
              local name="$1" directory="$2" command="$3"
              local index="${{#names[@]}}"
              names+=("$name")
              IFS= read -r -u 3 _
              (
                trap 'printf "\n" >&3' EXIT
                status=0
                ( cd "$directory" && eval "$command" ) 3>&- > "$logs/$index.log" 2>&1 || status=$?
                exit "$status"
              ) &
              pids+=("$!")
            }}
        "#},
        slots = slots,
    ));
    for (name, directory, command) in package_checks {
        script.push_str(&format!("check '{name}' '{directory}' '{command}'\n"));
    }
    script.push_str(indoc::indoc! {r#"
        failed=0
        if [ -n "$heavy_pid" ]; then
          wait "$heavy_pid" || true
          for index in "${!heavy_names[@]}"; do
            status=$(cat "$logs/heavy-$index.status" 2>/dev/null || true)
            status="${status:-1}"
            echo "::group::${heavy_names[$index]} (exit $status)"
            cat "$logs/heavy-$index.log" 2>/dev/null || true
            echo "::endgroup::"
            if [ "$status" -ne 0 ]; then
              echo "::error::${heavy_names[$index]} failed with exit code $status"
              failed=1
            fi
          done
        fi
        if [ "${#names[@]}" -gt 0 ]; then
          for index in "${!names[@]}"; do
            status=0
            wait "${pids[$index]}" || status=$?
            echo "::group::${names[$index]} (exit $status)"
            cat "$logs/$index.log" 2>/dev/null || true
            echo "::endgroup::"
            if [ "$status" -ne 0 ]; then
              echo "::error::${names[$index]} failed with exit code $status"
              failed=1
            fi
          done
        fi
        exec 3>&-
        exit "$failed"
    "#});
    script
}

/// Everything generated from Rust binaries: the OpenAPI clients in `apps/web`
/// (`gen-api`), the specta wasm wire types, the SDK's specs and generated
/// layer. These used to be checked by
/// three jobs in three workflows, each compiling the workspace again; one job
/// on one target dir builds the binaries once. The SDK regeneration reuses the
/// specs `gen-api` just wrote rather than rerunning it.
pub(crate) fn generated_code_job(main: bool) -> Job {
    Job::default()
        .name("Generated Code Check")
        .timeout_minutes(25u32)
        // Its own volume, so the `target` directory it keeps is the one its
        // last build left: the last job to finish on a tag replaces the volume.
        .runs_on(runners::Runner::Mid.with_cache_tag(if main {
            vars::TRAIN_STATIC_CODEGEN_CACHE_TAG
        } else {
            vars::WEB_CODEGEN_CACHE_TAG
        }))
        // The generators run once and are thrown away, so debug info is pure
        // cost: it made the 15 binaries 12.7 GB instead of 466 MB. Job-level,
        // so every cargo call here (the build step, gen-api, the docs and DCS
        // scripts, the specta recipes) resolves the same profile and reuses
        // one set of artifacts. No `profile.dev.package` overrides exist, so
        // this alone covers dependencies too.
        .add_env(("CARGO_PROFILE_DEV_DEBUG", "0"))
        // Link with mold, as the Rust check and test jobs do. Job-level for
        // the same reason: RUSTFLAGS is part of every unit's fingerprint.
        .add_env(("RUSTFLAGS", "-C link-arg=-fuse-ld=mold"))
        .add_step(checkout("Checkout Repo", false))
        .add_step(if main {
            steps::mount_web_codegen_cache_volume_main()
        } else {
            steps::mount_web_codegen_cache_volume()
        })
        .add_step(steps::reuse_cargo_target())
        .add_step(if main {
            steps::setup_nix()
        } else {
            steps::setup_nix_with_seed()
        })
        .add_step(
            steps::setup_reqs_web("Setup Prereqs", false)
                .timeout_minutes(vars::DEV_SHELL_TIMEOUT_MINUTES),
        )
        .add_step(if main {
            steps::configure_namespace_sccache_named(vars::MAIN_TESTS_WEB_CACHE_TAG.to_string())
        } else {
            steps::configure_namespace_sccache(vars::WEB_SCCACHE_NAME)
        })
        .add_step(steps::code_mode_assets())
        .add_step(build_schema_binaries())
        .add_step(generate_api_types())
        .add_step(regenerate_sdk())
        .add_step(verify_fresh(
            "Verify SDK generated code is fresh",
            "packages/sdk",
            "packages/sdk generated code is stale. Run 'just update-generated' in packages/sdk and commit the result.",
        ))
        // Last: its `cargo run -p` builds resolve features per package, so
        // running them earlier would make the steps above recompile.
        .add_step(check_specta_types())
        .add_step(steps::show_sccache_stats())
        .add_step(steps::teardown_nix())
        .add_step(steps::seal_cargo_target())
}

fn generated_code() -> Job {
    generated_code_job(false)
        .add_needs(PATH_CHECK)
        .cond(PATH_CHECK.outputs.codegen_changed.read().is_set())
}

/// Also runs the import cycle lint, which was a job of its own: it is one more
/// `biome lint` over the same changed files.
fn biome_check() -> Job {
    biome_check_against(None)
}

/// [`biome_check`] comparing against `base` when called on `main` (without
/// `--since`, `biome --changed` diffs against `origin/main` which is empty on
/// `main` itself).
pub(crate) fn biome_check_against(base: Option<Expr<Str>>) -> Job {
    let main = base.is_some();
    let run_with_since = |name: &str, cmd: &str, dir: xtask_paths::RepoDir<'static>| {
        let step = match &base {
            Some(base) => {
                let full_cmd = cmd.replace(" --changed", "");
                Step::new(name)
                    .run(format!(
                        r#"if [ -n "${{BASE:-}}" ]; then {cmd} --since="$BASE"; else {full_cmd}; fi"#
                    ))
                    .add_env(("BASE", base.clone()))
            }
            None => Step::new(name).run(cmd),
        };
        step.working_directory(dir)
    };
    let job = if main {
        Job::default()
            .name("Biome Check")
            .runs_on(runners::Runner::Small.with_cache_tag(vars::TRAIN_STATIC_WEB_CACHE_TAG))
    } else {
        gated_web_job("Biome Check").cond(PATH_CHECK.outputs.static_should_run.read().is_set())
    };
    job.timeout_minutes(20u32)
        .add_step(checkout("Checkout Repo", true))
        .add_step(steps::prepare_blobless_checkout())
        .add_step(steps::mount_nix_cache_volume())
        .add_step(if main {
            steps::setup_nix()
        } else {
            steps::setup_nix_with_seed()
        })
        .add_step(steps::setup_dev_shell())
        .add_step(run_with_since(
            "Run Biome",
            "biome ci --changed --no-errors-on-unmatched --error-on-warnings",
            xtask_paths::repo_dir!("apps/web"),
        ))
        .add_step(run_with_since(
            "Run Collaboration Package Biome",
            "biome ci --changed --no-errors-on-unmatched --error-on-warnings",
            xtask_paths::repo_dir!("packages/collaboration"),
        ))
        .add_step(run_with_since(
            "Cycles Import Check",
            "biome lint --changed --no-errors-on-unmatched --only=suspicious/noImportCycles",
            xtask_paths::repo_dir!("apps/web"),
        ))
        .add_step(run_with_since(
            "Collaboration Package Cycles Import Check",
            "biome lint --changed --no-errors-on-unmatched --only=suspicious/noImportCycles",
            xtask_paths::repo_dir!("packages/collaboration"),
        ))
        .add_step(check_platform_rules())
        .add_step(steps::teardown_nix())
}

pub(crate) fn test() -> Job {
    web_job(&format!("Test ({}/{TEST_SHARDS})", matrix::<Num>("shard")))
        .cond(
            PATH_CHECK
                .outputs
                .should_run
                .read()
                .is_set()
                .and(!input::<Bool>(super::web_app_tests::E2E_ONLY)),
        )
        .timeout_minutes(30u32)
        .runs_on(main_web_runner())
        .strategy(
            Strategy::default()
                .fail_fast(false)
                .matrix(serde_json::json!({ "shard": (1..=TEST_SHARDS).collect::<Vec<_>>() })),
        )
        .add_step(checkout("Checkout Repo", false))
        .add_step(steps::mount_web_test_cache_volume())
        .add_step(steps::setup_nix())
        .add_step(steps::setup_reqs_web("Setup", false))
        .add_step(main_web_sccache())
        .add_step(build_agent_fold_for_tests())
        .add_step(build_natural_time_for_tests())
        .add_step(restore_vitest_modules())
        .add_step(run_tests())
        .add_step(save_vitest_modules())
        .add_step(
            steps::upload_artifact(
                &format!("main-tests-report-web-{}", matrix::<Num>("shard")),
                VITEST_JUNIT,
            )
            .add_with(("if-no-files-found", "ignore"))
            .add_with(("retention-days", 7))
            .if_condition(always()),
        )
        .add_step(steps::teardown_nix())
}

/// The Vitest files a pull request can break: those it changes and those that
/// import what it changes (`vitest --changed` against `main`). The whole suite
/// runs only in `Main Tests`, after the merge, so without this a change merged
/// green while breaking a test it never ran. A change to `package.json` or the
/// Vitest config runs every file (Vitest's `forceRerunTriggers`).
///
/// It shares the `web-ci` volume with Typecheck and Biome
/// ([`vars::WEB_CI_CACHE_TAG`]). On a tag of its own (`web-ci-vitest`), one job
/// per run was its only writer, so few Namespace nodes held a copy, and about
/// one run in five landed on a node with none and started from an empty
/// volume: no `/nix`, `node_modules`, wasm packages or module cache, 15 minutes
/// instead of 8. The runner profile is the same either way. On a rare empty
/// volume, a same-repository PR still gets `/nix` from the seed and both wasm
/// packages from the HTTP cache. A fork's PR gets neither and builds them.
fn test_changed() -> Job {
    gated_web_job("Test (changed files)")
        .timeout_minutes(30u32)
        .runs_on(mid_web_runner())
        .add_step(checkout("Checkout Repo", true))
        .add_step(steps::prepare_blobless_checkout())
        .add_step(steps::mount_web_test_cache_volume())
        .add_step(steps::setup_nix_with_seed())
        .add_step(steps::setup_reqs_web("Setup", false))
        .add_step(steps::configure_namespace_sccache(vars::WEB_SCCACHE_NAME))
        .add_step(with_http_wasm_pkg_cache(build_agent_fold_for_tests()))
        .add_step(with_http_wasm_pkg_cache(build_natural_time_for_tests()))
        .add_step(drop_remote_cache_token())
        .add_step(run_changed_tests())
        .add_step(steps::teardown_nix())
}

/// Only the wasm builds need the remote cache's token, a workspace-wide write
/// token; the Vitest run executes the pull request's code and its whole
/// dependency tree, so it runs without it.
///
/// Clearing only `SCCACHE_WEBDAV_TOKEN=` left `SCCACHE_WEBDAV_ENDPOINT` set, so
/// any later compile (e.g. `scripts/agent-fold.test.ts` on a WASM cache miss)
/// started sccache against Namespace WebDAV with an empty token and failed with
/// HTTP 401. GitHub's `$GITHUB_ENV` cannot unset variables (an empty
/// `SCCACHE_WEBDAV_ENDPOINT=` still selects WebDAV in sccache and fails with
/// `endpoint is empty`), and `setup-nix-dev-shell`'s `$BASH_ENV` re-exports
/// `RUSTC_WRAPPER=.../sccache` in every bash step and nested script. We clear
/// all remote-cache vars and `RUSTC_WRAPPER` in `$GITHUB_ENV` (so no token or
/// endpoint reaches the step's environment), append `unset` to `$BASH_ENV` (so
/// bash steps and `just` recipes truly unset them after the Nix dev shell loads
/// and compile locally without sccache if ever invoked), remove the temp config
/// file, and stop any running sccache server that still holds the token in RAM.
fn drop_remote_cache_token() -> Step<Run> {
    Step::new("Drop the remote cache token").run(indoc::indoc! {r#"
        {
          echo "SCCACHE_WEBDAV_TOKEN="
          echo "SCCACHE_WEBDAV_ENDPOINT="
          echo "SCCACHE_WEBDAV_KEY_PREFIX="
          echo "SCCACHE_CONF="
          echo "RUSTC_WRAPPER="
        } >> "$GITHUB_ENV"
        if [ -n "${BASH_ENV:-}" ] && [ -f "$BASH_ENV" ]; then
          printf '\nunset SCCACHE_WEBDAV_TOKEN SCCACHE_WEBDAV_ENDPOINT SCCACHE_WEBDAV_KEY_PREFIX SCCACHE_CONF RUSTC_WRAPPER\n' >> "$BASH_ENV"
        fi
        sccache --stop-server || true
        pkill -x sccache 2>/dev/null || true
        rm -f "${RUNNER_TEMP:-}/sccache.toml"
    "#})
}

/// [`run_tests`] over the files [`test_changed`] picks, with the pull
/// requests' module cache and the local volume WASM package cache (no HTTP
/// cache, because the remote cache token was dropped in the previous step).
/// A merge-train batch, or a change to a file most tests import, can select
/// nearly the whole suite in one unsharded run. Vitest's main process keeps every
/// file's results, and with passing tests' console output that outgrew Node's
/// default 4 GB heap; the Mid runner has 32 GB. Passing tests' output is dropped.
fn run_changed_tests() -> Step<Run> {
    with_volume_wasm_pkg_cache(
        Step::new("Test changed files")
            .run("bun run test --changed origin/main --passWithNoTests --silent=passed-only")
            .add_env(("NODE_OPTIONS", "--max-old-space-size=8192"))
            .add_env((
                "VITEST_MODULE_CACHE_DIR",
                vars::VITEST_MODULE_CACHE_VOLUME_DIR,
            ))
            .working_directory(xtask_paths::repo_dir!("apps/web")),
    )
}

/// The functional suite bundles fixtures that import every wasm package, so this
/// job restores or builds them; unchanged packages come from its volume.
pub(crate) fn functional() -> Job {
    browser_job(
        &format!(
            "Functional Tests ({}/{FUNCTIONAL_TEST_SHARDS})",
            matrix::<Num>("shard")
        ),
        PATH_CHECK.outputs.should_run,
    )
    .timeout_minutes(20u32)
    .runs_on(main_e2e_runner())
    .strategy(
        Strategy::default().fail_fast(false).matrix(
            serde_json::json!({ "shard": (1..=FUNCTIONAL_TEST_SHARDS).collect::<Vec<_>>() }),
        ),
    )
    .add_env(("PLAYWRIGHT_JUNIT_DIR", PLAYWRIGHT_JUNIT_DIR.as_str()))
    .add_step(checkout("Checkout Repo", false))
    .add_step(steps::mount_web_build_check_cache_volume(true))
    .add_step(steps::setup_nix())
    .add_step(steps::setup_reqs_web("Setup", true))
    .add_step(main_web_sccache())
    .add_step(steps::start_sccache_server())
    .add_step(build_wasm_for_functional_tests())
    .add_step(run_functional_tests())
    .add_step(
        steps::upload_artifact(
            &format!("main-tests-report-functional-{}", matrix::<Num>("shard")),
            PLAYWRIGHT_JUNIT_DIR,
        )
        .add_with(("if-no-files-found", "ignore"))
        .add_with(("retention-days", 7))
        .if_condition(always()),
    )
    .add_step(steps::show_sccache_stats())
    .add_step(steps::teardown_nix())
}

/// Browser suites that only need the agent-fold package, including the ones that
/// run only when their paths change. Apart from vitest and the app build so
/// neither waits for them.
pub(crate) fn browser() -> Job {
    browser_job("Browser Tests", PATH_CHECK.outputs.should_run)
        .timeout_minutes(20u32)
        .runs_on(main_e2e_runner())
        .add_env(("PLAYWRIGHT_JUNIT_DIR", PLAYWRIGHT_JUNIT_DIR.as_str()))
        .add_step(checkout("Checkout Repo", false))
        .add_step(steps::mount_web_test_cache_volume())
        .add_step(steps::setup_nix())
        .add_step(steps::setup_reqs_web("Setup", true))
        .add_step(main_web_sccache())
        .add_step(build_agent_fold_for_tests().id(BROWSER_SETUP.id()))
        .add_step(run_signup_browser_tests())
        .add_step(run_i18n_browser_tests())
        .add_step(run_database_browser_tests())
        .add_step(run_comments_browser_tests())
        .add_step(run_local_runtime_browser_tests())
        .add_step(
            steps::upload_artifact("main-tests-report-browser", PLAYWRIGHT_JUNIT_DIR)
                .add_with(("if-no-files-found", "ignore"))
                .add_with(("retention-days", 7))
                .if_condition(always()),
        )
        .add_step(steps::teardown_nix())
}

/// The presentation editor suite: the real pptx engine wasm over the corpus
/// decks, and collaboration over the sync Worker in Miniflare. Sharded across
/// [`PPTX_TEST_SHARDS`] machines so the corpus stays well inside its timeout.
pub(crate) fn pptx_browser() -> Job {
    browser_job(
        &format!(
            "Presentation Browser Tests ({}/{PPTX_TEST_SHARDS})",
            matrix::<Num>("shard")
        ),
        PATH_CHECK.outputs.pptx_changed,
    )
    .timeout_minutes(25u32)
    .runs_on(main_e2e_runner())
    .strategy(
        Strategy::default()
            .fail_fast(false)
            .matrix(serde_json::json!({ "shard": (1..=PPTX_TEST_SHARDS).collect::<Vec<_>>() })),
    )
    .add_env(("PLAYWRIGHT_JUNIT_DIR", PLAYWRIGHT_JUNIT_DIR.as_str()))
    .add_step(checkout("Checkout Repo", false))
    .add_step(steps::mount_web_build_check_cache_volume(true))
    .add_step(steps::setup_nix())
    .add_step(steps::setup_reqs_web("Setup", true))
    .add_step(main_web_sccache())
    .add_step(steps::start_sccache_server())
    .add_step(build_pptx_browser_test_packages())
    .add_step(fetch_pptx_corpus_decks())
    .add_step(run_pptx_browser_tests())
    .add_step(upload_pptx_browser_results())
    .add_step(
        steps::upload_artifact(
            &format!("main-tests-report-pptx-{}", matrix::<Num>("shard")),
            PLAYWRIGHT_JUNIT_DIR,
        )
        .add_with(("if-no-files-found", "ignore"))
        .add_with(("retention-days", 7))
        .if_condition(always()),
    )
    .add_step(steps::show_sccache_stats())
    .add_step(steps::teardown_nix())
}

fn browser_job(name: &str, changed: JobOutput<Flag>) -> Job {
    web_job(name).cond(
        changed
            .read()
            .is_set()
            .and(!input::<Bool>(super::web_app_tests::UNITS_ONLY)),
    )
}

fn gated_web_job(name: &str) -> Job {
    web_job(name).cond(PATH_CHECK.outputs.should_run.read().is_set())
}

fn web_job(name: &str) -> Job {
    Job::default()
        .add_needs(PATH_CHECK)
        .name(name)
        .runs_on(web_runner())
}

/// `full_history` fetches every commit and tree but no blob up front: `biome
/// --changed` needs the merge base and the icon permanence check a few old
/// blobs, which git then fetches on demand. Fetching full history with every
/// blob took Typecheck and Biome Check about 40 s.
pub(crate) fn checkout(name: &str, full_history: bool) -> Step<Use> {
    let checkout = ActionsCheckout::new(name);
    let checkout = if full_history {
        checkout.fetch_depth(0).filter("blob:none")
    } else {
        checkout
    };
    checkout.step().zizmor_ignore(
        ZizmorRule::Artipacked,
        "check and preview steps run git and scripts from the checkout",
    )
}

/// The filter reads the PR's files from the API and [`detect_schema_changes`]
/// reads trees and a few blobs, so path-check fetches no blobs up front and
/// writes almost no work tree: 18 s became 6 s on the tiny runner.
fn path_check_checkout() -> Step<Use> {
    ActionsCheckout::new("Checkout Repo")
        .filter("blob:none")
        .sparse_checkout(".github")
        .step()
        .zizmor_ignore(
            ZizmorRule::Artipacked,
            "path-check runs git over the PR's commits",
        )
}

/// Whether a pull request can change generated output. Schemas come from
/// `utoipa`, `specta` and `schemars` items, so a Rust file naming none of them,
/// before or after the change, can't alter one. Replayed over 1,021 commits on
/// `main` (a span where the job blocked every merge, so any schema change shipped
/// with its generated output): this skips 44% of them and missed none of the 378
/// that changed generated output. A schema crate's version change still counts.
pub(crate) fn detect_schema_changes_against(base: Option<Expr<Str>>) -> Step<Run> {
    let step = Step::new("Detect schema changes")
        .run(DETECT_SCHEMA_CHANGES)
        .id(CODEGEN.id())
        .add_env(("CODEGEN_INPUTS", FILTER.outputs.codegen_inputs.read()));
    match base {
        Some(base) => step.add_env(("SCHEMA_BASE", base)),
        None => step,
    }
}

fn detect_schema_changes() -> Step<Run> {
    detect_schema_changes_against(None)
}

/// The checkout is blobless, so `git diff` and `git show` fetch blobs as they
/// read them. Each read is its own command, so a failed fetch fails the step
/// instead of reading as "no schema item"; a file absent from one revision is
/// skipped by a tree lookup, which needs no blob.
const DETECT_SCHEMA_CHANGES: &str = indoc::indoc! {r#"
    set -euo pipefail
    result() {
      echo "$1"
      echo "codegen_changed=$2" >> "$GITHUB_OUTPUT"
      exit 0
    }
    [ "$CODEGEN_INPUTS" = true ] && result "A generator input changed." true
    # On a PR merge commit the first parent is the base branch; on a main batch
    # SCHEMA_BASE supplies the lane's last passing commit.
    base="${SCHEMA_BASE:-$(git cat-file -p HEAD | sed -n 's/^parent //p' | sed -n 1p)}"
    [ -n "$base" ] || result "No base commit to compare with." true
    git fetch -q --depth=1 origin "$base"
    names='utoipa|ToSchema|IntoParams|specta|schemars|JsonSchema'
    manifests=$(git diff "$base" HEAD -- Cargo.toml Cargo.lock)
    if grep -E "^[-+].*($names)" <<< "$manifests"; then
      result "A schema crate's version changed." true
    fi
    changed=$(git diff --name-only --no-renames "$base" HEAD -- 'crates/*.rs' 'services/*.rs')
    while IFS= read -r file; do
      [ -n "$file" ] || continue
      for revision in HEAD "$base"; do
        [ -n "$(git ls-tree "$revision" -- "$file")" ] || continue
        contents=$(git show "$revision:$file")
        if grep -E "$names" <<< "$contents" > /dev/null; then
          result "$file names a schema item." true
        fi
      done
    done <<< "$changed"
    result "No changed Rust file names a schema item." false
"#};

fn paths_filter() -> Step<Use> {
    paths_filter_against(None)
}

/// [`paths_filter`], against `base` instead of the pull request's base.
pub(crate) fn paths_filter_against(base: Option<Expr<Str>>) -> Step<Use> {
    let artifact_paths = crate::workflows::web_artifact_paths::yaml_list("  ");
    let static_paths = crate::workflows::web_artifact_paths::yaml_list_without_rust_build("  ");
    let also_checked = "  - 'services/lexical_service/**'\n  - 'packages/sdk/**'\n  - 'packages/sdk-docs/**'\n  - 'services/ai_editing_service/**'\n  - 'services/mcp_chatgpt_service/**'\n  - 'packages/code-mode-sdk/**'\n  - 'packages/muppet/**'\n  - 'packages/teammate/**'\n  - 'packages/starter-agent/**'\n  - 'tooling/scripts/starter-agent-lock.sh'\n  - 'crates/ai/code_mode/agent_code_mode/SKILL.md'\n  - '.github/actions/setup-reqs-web/**'\n";

    // `static_should_run` starts Typecheck and Biome, which build no wasm, so
    // the workspace manifests and toolchain are left out of it.
    // `codegen_inputs` holds the `gen-api` scripts and the SDK and docs packages
    // that hold generated output; [`detect_schema_changes`] reads Rust changes
    // from git. xtask, flake.nix, the Nix dev-shell action, and
    // this workflow file do not change generated output, so they must not start
    // that job. The Nix dev-shell action is also omitted from `should_run` so
    // Typecheck stays off for a shell-only tweak. Workflow YAML drift is `check
    // generated workflows`. `i18n_changed` covers what the interface language
    // browser tests render: translations, the menu primitives, and settings
    // navigation. `database_grid_changed` covers the database browser
    // tests: the grid, the timeline with the Gantt it draws, and the filter
    // panel and parts both database editors share.
    // `comments_changed` covers the comment card browser tests: the markdown
    // comment margin, its mark plugin, and the message row and menu its cards
    // render.
    // `local_runtime_changed` covers the desktop local runtime setup browser
    // tests: the setup feature, the This computer and machine setup views it
    // is mounted in, and the macrod bridge.
    // `pptx_changed` covers
    // the presentation editor suite: the editor, the engine wasm crate and its
    // web wrapper, the sync Worker (with the crates it compiles) and the
    // collaboration package its collaboration tests run on, the recipes, and
    // the lockfiles and toolchain both builds read. Shared UI it renders is
    // left to the nightly run, which runs every suite.
    let filters = format!(
        "should_run:\n{artifact_paths}{also_checked}static_should_run:\n{static_paths}{also_checked}codegen_inputs:\n  - 'apps/web/scripts/generate-api-schema.ts'\n  - 'apps/web/scripts/services.ts'\n  - 'packages/sdk/**'\n  - 'apps/docs/**'\n  - '.github/actions/setup-reqs-web/**'\ni18n_changed:\n  - 'apps/web/tests/ui/i18n/**'\n  - 'apps/web/src/lib/i18n/**'\n  - 'apps/web/src/lib/core/component/ContextMenu.tsx'\n  - 'apps/web/src/lib/core/constant/settingsTabsConfig.tsx'\n  - 'apps/web/src/components/ui/components/Dropdown.tsx'\n  - 'apps/web/src/features/settings/**'\ndatabase_grid_changed:\n  - 'apps/web/tests/ui/database/**'\n  - 'apps/web/src/features/database/**'\n  - 'apps/web/src/features/database-shared/**'\n  - 'apps/web/src/components/gantt/**'\ncomments_changed:\n  - 'apps/web/tests/ui/comments/**'\n  - 'apps/web/src/features/block-md/comments/**'\n  - 'apps/web/src/lib/core/comments/**'\n  - 'apps/web/src/features/channel/Message/**'\n  - 'apps/web/src/lib/core/component/LexicalMarkdown/plugins/comments/**'\n  - 'apps/web/src/components/ui/components/Dropdown.tsx'\nlocal_runtime_changed:\n  - 'apps/web/tests/ui/local-runtime/**'\n  - 'apps/web/src/features/local-runtime/**'\n  - 'apps/web/src/features/settings/components/local-runtime-*'\n  - 'apps/web/src/features/settings/components/runtime-setup-steps*'\n  - 'apps/web/src/lib/tauri/macrod.ts'\n{PPTX_PATHS}"
    );
    // Two commits: the filter diffs their trees. A change to how the suites
    // run (the workflows `Main Tests` calls, their generator, an action they
    // use) runs every suite, so a broken test command cannot pass by skipping.
    match base {
        Some(base) => {
            DornyPathsFilter::new("Filter changed paths", format!("{filters}{SUITE_PATHS}"))
                .base(base)
                .r#ref(github().sha())
        }
        None => DornyPathsFilter::new("Filter changed paths", filters),
    }
    .step()
    .id(FILTER.id())
}

/// The `pptx_changed` filter: what the presentation editor browser suite
/// builds and loads.
const PPTX_PATHS: &str = "pptx_changed:\n  - 'apps/web/tests/engines/pptx/**'\n  - 'apps/web/scripts/sandboxed-frame-bundle.ts'\n  - 'apps/web/src/features/block-pptx/**'\n  - 'apps/web/src/lib/core/pptx-engine/**'\n  - 'apps/web/src/lib/service-clients/service-sync/**'\n  - 'crates/engines/pptx/pptx_engine/**'\n  - 'crates/engines/pptx/pptx_engine_wasm/**'\n  - 'crates/engines/font_db/**'\n  - 'services/sync_service/**'\n  - 'crates/types/models/macro_sync_service_jwt/**'\n  - 'crates/platform/telemetry/worker_rs_otel/**'\n  - 'packages/collaboration/**'\n  - 'apps/web/justfile'\n  - 'apps/web/scripts/cached-wasm-build.sh'\n  - 'apps/web/scripts/wasm-cache-key.ts'\n  - 'package.json'\n  - 'bun.lock'\n  - 'Cargo.toml'\n  - 'Cargo.lock'\n  - 'rust-toolchain.toml'\n";

/// The `suite_changed` filter: the files that decide how `Main Tests` or the
/// web/e2e train lanes run the web suites.
const SUITE_PATHS: &str = "suite_changed:\n  - '.github/workflows/main_tests.yml'\n  - '.github/workflows/train_web.yml'\n  - '.github/workflows/train_e2e.yml'\n  - '.github/workflows/web-app-tests.yml'\n  - '.github/actions/**'\n  - 'tooling/xtask/crates/xtask_workflows/**'\n";

/// Build every schema binary the later steps run in one cargo invocation:
/// the OpenAPI bins (`gen-api` owns the list) and `gen_tool_schemas`, which
/// `gen-api`'s DCS tool types and the docs pages both run. Without
/// `--package`, cargo resolves features across the whole workspace, so the
/// scripts' own `cargo build --bin …` calls resolve the same artifacts and
/// finish without compiling.
fn build_schema_binaries() -> Step<Run> {
    Step::new("Build schema binaries").run(indoc::indoc! {r#"
        set -euo pipefail
        read -ra openapi_bins <<< "$(cd apps/web && bun scripts/generate-api-schema.ts --print-cargo-bins)"
        SQLX_OFFLINE=true cargo build "${openapi_bins[@]}" --bin gen_tool_schemas \
          --bin agent_fold_types --bin export_review_types
    "#})
}

fn generate_api_types() -> Step<Run> {
    Step::new("Generate API Types")
        .run("bun run gen-api -- --check")
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

/// `gen-api` covers the OpenAPI clients; the types specta writes from the
/// wire types of the three browser wasm crates, the dynamic-UI view and the
/// agent review types are regenerated here, so a Rust change cannot leave them
/// behind.
fn check_specta_types() -> Step<Run> {
    Step::new("Check Specta Types")
        .run(indoc::indoc! {r#"
            just gen-agent-fold-types
            just gen-database-sql-types
            just gen-dynamic-ui-types
            just gen-agent-review-types
            just gen-pptx-engine-types
            changes=$(git status --porcelain -- src/lib/service-clients/service-agent-fold/generated src/lib/core/database-sql/generated src/features/dynamic-ui/generated ../../packages/lexical-core/generated src/lib/service-clients/service-agent-reviews/generated ../../packages/sdk/generated/agent-reviews src/lib/core/pptx-engine/generated)
            if [ -n "$changes" ]; then
              printf '%s\n' "$changes"
              echo "Generated specta types are stale. Run 'just gen-agent-fold-types', 'just gen-database-sql-types', 'just gen-dynamic-ui-types', 'just gen-agent-review-types' and 'just gen-pptx-engine-types' in apps/web and commit the result."
              exit 1
            fi
        "#})
        .working_directory(xtask_paths::repo_dir!("apps/web"))
        // The agent fold and review exporters come from the schema build step
        // and reuse its feature resolution. The other exporters build separately
        // with their CLI or TypeScript features.
        .add_env((
            "SPECTA_BIN_DIR",
            format!("{}/target/debug", github().workspace()),
        ))
}

/// The tail of `just update-generated` in `packages/sdk`: its first line reruns
/// `gen-api`, whose specs the step before this one already wrote, so only the
/// copy into `specs/` and the client generation run here.
fn regenerate_sdk() -> Step<Run> {
    Step::new("Regenerate SDK code")
        .run(indoc::indoc! {r#"
            bun install --frozen-lockfile
            bun run sync-specs
            bun run generate
        "#})
        .working_directory(xtask_paths::repo_dir!("packages/sdk"))
}

fn verify_fresh(name: &str, dir: &str, stale_message: &str) -> Step<Run> {
    Step::new(name).run(format!(
        r#"if [ -n "$(git status --porcelain -- {dir})" ]; then
  echo "{stale_message}"
  git status --porcelain -- {dir}
  git diff -- {dir} | head -200
  exit 1
fi
"#
    ))
}

/// Runs the browser-floor and native media permission ast-grep rules here
/// because Conventions, which runs every ast-grep rule, is not a required check.
fn check_platform_rules() -> Step<Run> {
    Step::new("Check Browser Floor and Native Permissions").run(
        "bunx --yes @ast-grep/cli@0.44.1 scan --filter '^(tsx?-browser-floor-apis|plist-media-.+)$'",
    )
}

// Keep cold Rust/WASM compilation outside Vitest’s five-minute setup hook.
fn build_agent_fold_for_tests() -> Step<Run> {
    with_volume_wasm_pkg_cache(
        Step::new("Build agent-fold WASM for tests")
            .run("just build-agent-fold-wasm")
            .working_directory(xtask_paths::repo_dir!("apps/web"))
            .timeout_minutes(15u32),
    )
}

fn build_natural_time_for_tests() -> Step<Run> {
    with_volume_wasm_pkg_cache(
        Step::new("Build natural-time WASM for tests")
            .run("just build-natural-time-wasm")
            .working_directory(xtask_paths::repo_dir!("apps/web"))
            .timeout_minutes(15u32),
    )
}

/// Reuse unchanged wasm packages from the node's cache volume, then from
/// Namespace's HTTP cache. Both are writable by every PR job, so only PR jobs
/// read them; deploys keep their own (`build_web_app`).
fn with_wasm_pkg_cache(step: Step<Run>) -> Step<Run> {
    with_http_wasm_pkg_cache(with_volume_wasm_pkg_cache(step))
}

/// Adds Namespace's HTTP cache to a wasm build that already reads the volume's,
/// for PR jobs only. It needs the remote sccache's credentials
/// (`configure_namespace_sccache`); without them it builds as before.
fn with_http_wasm_pkg_cache(step: Step<Run>) -> Step<Run> {
    step.add_env(("WASM_PKG_HTTP_CACHE", "1"))
}

/// [`with_wasm_pkg_cache`] without Namespace's HTTP cache, which pull
/// requests write, for the suites on [`main_web_runner`].
fn with_volume_wasm_pkg_cache(step: Step<Run>) -> Step<Run> {
    step.add_env(("WASM_PKG_CACHE_DIR", vars::WASM_PKG_CACHE_DIR))
}

/// Each shard's Vitest module cache, in the Actions cache, by shard.
fn vitest_modules_key_prefix() -> String {
    format!("vitest-modules-{}-", matrix::<Num>("shard"))
}

/// The cache volume keeps Vitest's module cache only from a job that passes:
/// Namespace discards what a failed job wrote. So a red `main` kept its cache
/// cold on every run. The newest copy a failed run saved (`save_vitest_modules`)
/// is laid over the volume's; entries are named by their content, so a file
/// both have is the same file.
fn restore_vitest_modules() -> Step<Use> {
    ActionsCacheRestore::new(
        "Restore Vitest module cache",
        vars::VITEST_MODULE_CACHE_VOLUME_DIR,
        format!(
            "{}{}-{}",
            vitest_modules_key_prefix(),
            github().run_id(),
            github().run_attempt()
        ),
    )
    .restore_keys(vitest_modules_key_prefix())
    .step()
    .continue_on_error(true)
}

/// Saves the module cache when the job failed, which the volume then drops; a
/// passing job's cache stays on the volume, so it adds no Actions cache entry.
fn save_vitest_modules() -> Step<Use> {
    ActionsCacheSave::new(
        "Save Vitest module cache",
        vars::VITEST_MODULE_CACHE_VOLUME_DIR,
        format!(
            "{}{}-{}",
            vitest_modules_key_prefix(),
            github().run_id(),
            github().run_attempt()
        ),
    )
    .step()
    .if_condition(failure())
    .continue_on_error(true)
}

/// `bun run test` enables Vitest's filesystem module cache; the cache volume
/// keeps it warm across jobs, and [`with_volume_wasm_pkg_cache`] lets
/// `scripts/agent-fold.test.ts` reuse the WASM already built one step earlier.
fn run_tests() -> Step<Run> {
    with_volume_wasm_pkg_cache(
        Step::new("Test")
            .run(
                r#"bun run test --shard="${SHARD}/${SHARDS}" --reporter=default --reporter=junit --outputFile.junit="$JUNIT""#,
            )
            .add_env(("SHARD", matrix::<Num>("shard")))
            .add_env(("SHARDS", TEST_SHARDS.to_string()))
            .add_env(("JUNIT", VITEST_JUNIT.as_str()))
            .add_env((
                "VITEST_MODULE_CACHE_DIR",
                vars::VITEST_MODULE_CACHE_VOLUME_DIR,
            ))
            .working_directory(xtask_paths::repo_dir!("apps/web")),
    )
}

fn build_wasm_for_functional_tests() -> Step<Run> {
    with_volume_wasm_pkg_cache(
        PR_WASM_ENV.into_iter().fold(
            Step::new("Build wasm packages")
                .run("just build-wasm")
                .working_directory(xtask_paths::repo_dir!("apps/web")),
            Step::add_env,
        ),
    )
}

fn run_functional_tests() -> Step<Run> {
    Step::new("Functional Browser Tests")
        .run("just test-functional --shard=\"${SHARD}/${SHARDS}\"")
        .add_env(("FUNCTIONAL_TEST_WORKERS", "8"))
        .add_env(("SHARD", matrix::<Num>("shard")))
        .add_env(("SHARDS", FUNCTIONAL_TEST_SHARDS.to_string()))
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

/// The last step of the setup every browser suite needs.
const BROWSER_SETUP: StepHandle<()> = StepHandle::new("browser_setup", ());

/// A suite after the first runs whenever their shared setup succeeded, even
/// when an earlier suite failed, so one failure doesn't hide the others.
fn after_the_browser_setup(selected: Expr<Bool>) -> Expr<Bool> {
    (!cancelled())
        .and(BROWSER_SETUP.outcome().eq("success"))
        .and(selected)
}

/// Sign-in, sign-up, and onboarding against their fake backends: real views in
/// Chromium, no network, so they run on every web PR.
fn run_signup_browser_tests() -> Step<Run> {
    Step::new("Sign-up Browser Tests")
        .run("just test-signup-browser")
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

/// Menus in every interface language, failing on clipped labels. Only when
/// translations or the surfaces they render on change. A cached browser skips
/// `--with-deps`, which installs the Thai, CJK, and Devanagari fonts; without
/// them Chromium draws each character as a box and long labels look clipped.
fn run_i18n_browser_tests() -> Step<Run> {
    Step::new("Interface Language Browser Tests")
        .run("bunx playwright install-deps chromium\njust test-i18n-browser")
        .if_condition(after_the_browser_setup(
            PATH_CHECK.outputs.i18n_changed.read().is_set(),
        ))
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

/// Rows and cells measured under remote presence in Chromium. Only when the
/// database grid changes.
fn run_database_browser_tests() -> Step<Run> {
    Step::new("Database Grid Browser Tests")
        .run("bunx playwright install-deps chromium\njust test-database-browser")
        .if_condition(after_the_browser_setup(
            PATH_CHECK.outputs.database_grid_changed.read().is_set(),
        ))
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

/// Comment cards beside marked text, and the narrow message header and action
/// menu they render, in Chromium. Only when those surfaces change.
fn run_comments_browser_tests() -> Step<Run> {
    Step::new("Comment Browser Tests")
        .run("bunx playwright install-deps chromium\njust test-comments-browser")
        .if_condition(after_the_browser_setup(
            PATH_CHECK.outputs.comments_changed.read().is_set(),
        ))
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

/// The desktop local runtime setup over a scripted runtime in Chromium. Only
/// when that setup changes.
fn run_local_runtime_browser_tests() -> Step<Run> {
    Step::new("Local Runtime Setup Browser Tests")
        .run("bunx playwright install-deps chromium\njust test-local-runtime-browser")
        .if_condition(after_the_browser_setup(
            PATH_CHECK.outputs.local_runtime_changed.read().is_set(),
        ))
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

/// The pptx engine wasm and the sync Worker the presentation suite loads.
fn build_pptx_browser_test_packages() -> Step<Run> {
    with_volume_wasm_pkg_cache(
        Step::new("Build pptx engine WASM and sync Worker")
            .run("just build-pptx-engine-wasm build-sync-worker")
            .working_directory(xtask_paths::repo_dir!("apps/web"))
            .timeout_minutes(20u32),
    )
}

/// The real-world corpus decks the suite opens are in Git LFS, which the
/// checkout leaves as pointer files.
fn fetch_pptx_corpus_decks() -> Step<Run> {
    Step::new("Fetch real-world pptx decks")
        .run("git lfs pull --include 'crates/engines/pptx/pptx_engine/tests/corpus/wild/*'")
}

/// The presentation editor's rendering, editing and collaboration in Chromium.
fn run_pptx_browser_tests() -> Step<Run> {
    Step::new("Presentation Browser Tests")
        .run("bunx playwright install-deps chromium\njust test-pptx-browser --shard=\"${SHARD}/${SHARDS}\"")
        .add_env(("SHARD", matrix::<Num>("shard")))
        .add_env(("SHARDS", PPTX_TEST_SHARDS.to_string()))
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

/// The failed tests' traces and screenshots (`test-results`), which hold the
/// page's console and network: CI runs Playwright's headless shell, which a
/// local run usually doesn't.
fn upload_pptx_browser_results() -> Step<Use> {
    steps::upload_artifact(
        &format!("pptx-browser-test-results-{}", matrix::<Num>("shard")),
        xtask_paths::runtime_path!("apps/web/tests/engines/pptx/test-results"),
    )
    .add_with(("if-no-files-found", "ignore"))
    .add_with(("retention-days", 7))
    .if_condition(failure())
}

const CAPTCHA_LAB_GATE: &str = indoc::indoc! {r#"
    bun install --frozen-lockfile
    bun run check:gate
"#};

/// The CAPTCHA vision lab's checks that start no browser. The lab is outside
/// the root workspace, so it has its own install. Run in every Typecheck so
/// the lab's isolation test scans the whole repo before a merge. Its browser tests run in
/// `captcha_vision_lab.rs`, which gates nothing.
fn run_captcha_vision_lab_gate() -> Step<Run> {
    Step::new("CAPTCHA Vision Lab Checks")
        .run(CAPTCHA_LAB_GATE.trim_end())
        .working_directory(xtask_paths::repo_dir!("packages/captcha-vision-lab"))
}

/// Whole-program LTO costs the fig, psd and ai engines about 40 s each and only
/// makes them faster to run, which a PR's tests and preview don't need. Deploys
/// keep it. The wasm package key includes them (`wasm-cache-key.ts`), so a PR
/// build of these three never reuses a deploy's or the reverse; deploys keep
/// their packages in a cache of their own anyway (`build_web_app`).
const PR_WASM_ENV: [(&str, &str); 6] = [
    ("CARGO_PROFILE_FIG_ENGINE_WASM_LTO", "off"),
    ("CARGO_PROFILE_FIG_ENGINE_WASM_CODEGEN_UNITS", "16"),
    ("CARGO_PROFILE_PSD_ENGINE_WASM_LTO", "off"),
    ("CARGO_PROFILE_PSD_ENGINE_WASM_CODEGEN_UNITS", "16"),
    ("CARGO_PROFILE_AI_ENGINE_WASM_LTO", "off"),
    ("CARGO_PROFILE_AI_ENGINE_WASM_CODEGEN_UNITS", "16"),
];

pub(crate) fn with_pr_wasm_env(step: Step<Run>) -> Step<Run> {
    with_wasm_pkg_cache(PR_WASM_ENV.into_iter().fold(step, Step::add_env))
}
