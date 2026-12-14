use super::*;

#[test]
fn android_native_check_is_an_unconditional_required_merge_check() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let android = job(&yaml, "android-native-check", "typescript");
    assert!(
        !android.contains("\n    if:"),
        "native enforcement must always run (steps may be gated, the job may not): {android}"
    );
    assert!(
        !android.contains("fetch-depth"),
        "shallow checkout; the base commit is fetched by the step: {android}"
    );
    assert!(
        android.contains("git cat-file -p HEAD | sed -n 's/^parent //p' | head -1")
            && !android.contains("github.event.pull_request.base.sha"),
        "the base is the merge commit's first parent, not the event payload: {android}"
    );
    assert!(android.contains("bun scripts/android-version-check.mjs"));
    // The gate runs the PR's code, so it reads the watcher's commit status
    // instead of signing in to Google Play.
    assert!(android.contains("pr_commit_statuses android-play/live"));
    assert!(android.contains("statuses: read"));
    assert!(!android.contains("id-token"));
    // skip-android-update bypasses the bump too, like skip-ios-update: the
    // labels are read first, and the version check only runs without it.
    let labels = android.find("id: labels").expect("labels step");
    let version = android
        .find("id: android-version")
        .expect("version check step");
    assert!(
        labels < version,
        "labels must be read before the version check: {android}"
    );
    let version_step = android[version..]
        .split("\n    - ")
        .next()
        .expect("version check step body");
    assert!(
        version_step.contains("if: steps.labels.outputs.skip != 'true'"),
        "the version check runs only without the skip label: {android}"
    );
    // A skipped PR never releases, so it may not raise the Android floor.
    let floor = android
        .find("--skip-release")
        .expect("skip-label floor check step");
    let floor_step = android[..floor]
        .rsplit("\n    - ")
        .next()
        .expect("floor check step body");
    assert!(
        floor_step.contains("if: steps.labels.outputs.skip == 'true'"),
        "the floor check runs only with the skip label: {android}"
    );
    assert!(
        !android.contains("!steps.labels"),
        "never negate a comparison with a leading `!`: {android}"
    );
}

fn filters(yaml: &str) -> (&str, &str) {
    let filters = yaml
        .split("filters: |")
        .nth(1)
        .and_then(|rest| rest.split("id: filter").next())
        .expect("path-check filters");
    filters
        .split_once("codegen_inputs:")
        .expect("should_run block, then the code generation inputs")
}

/// A job's rendered YAML, from its id up to the next job's id. Slicing by id
/// keeps the job's `needs:` and `if:`, which render before its `name:`.
fn job<'a>(yaml: &'a str, id: &str, next_id: &str) -> &'a str {
    yaml.split(&format!("\n  {id}:\n"))
        .nth(1)
        .and_then(|rest| rest.split(&format!("\n  {next_id}:\n")).next())
        .unwrap_or_else(|| panic!("{id} job"))
}

/// The last job's rendered YAML, from its id to the end.
fn last_job<'a>(yaml: &'a str, id: &str) -> &'a str {
    yaml.split(&format!("\n  {id}:\n"))
        .nth(1)
        .unwrap_or_else(|| panic!("{id} job"))
}

#[test]
fn nix_dev_shell_does_not_start_typecheck() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let (should_run, _) = filters(&yaml);
    assert!(
        !should_run.contains("setup-nix-dev-shell"),
        "Typecheck runs on should_run; nix-dev-shell must not be in it: {should_run}"
    );
    assert!(
        should_run.contains("setup-reqs-web"),
        "web setup action still belongs in should_run: {should_run}"
    );
}

/// The iOS merge gate is required through `CI gate`, not the ruleset.
#[test]
fn ios_native_check_gates_only_native_changes() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let gate = last_job(&yaml, "ios-native-check");
    assert!(
        gate.contains("name: iOS Native Check"),
        "gate job name is a check name: {gate}"
    );
    assert!(
        gate.contains("predicate-quantifier: every"),
        "negated path filters need the `every` quantifier: {gate}"
    );
    assert!(
        gate.contains("!apps/web/tauri/**/*.md"),
        "documentation must not trigger an iOS native release: {gate}"
    );
    assert!(
        gate.contains("!apps/web/tauri/**/desktop-*/**"),
        "macOS CEF files must not trigger an iOS native release: {gate}"
    );
    // `!` binds tighter than `==` in GitHub expressions: `!x == 'true'` is
    // always false, which silently skipped every gated step.
    assert!(
        !gate.contains("!steps.labels"),
        "never negate a comparison with a leading `!`: {gate}"
    );
    assert!(
        gate.contains("steps.labels.outputs.skip != 'true'"),
        "gated steps run when the skip label is absent: {gate}"
    );
}

#[test]
fn typecheck_runs_lexical_service_check_and_tests() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let typescript = job(&yaml, "typescript", "generated-code");
    assert!(
        typescript.contains("bun run check"),
        "Typecheck must type-check lexical-service: {typescript}"
    );
    assert!(
        typescript.contains("bun test src"),
        "Typecheck must run lexical-service endpoint tests: {typescript}"
    );
    assert!(
        typescript.contains("services/lexical_service"),
        "lexical-service steps must run in the service directory: {typescript}"
    );
}

#[test]
fn sdk_and_documentation_changes_run_their_checks() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let (should_run, _) = filters(&yaml);
    assert!(should_run.contains("packages/sdk/**"));
    assert!(should_run.contains("packages/sdk-docs/**"));
    let typescript = job(&yaml, "typescript", "generated-code");
    let install = typescript
        .find("name: Install SDK Documentation Dependencies")
        .expect("SDK documentation dependencies install");
    let checks = typescript
        .find("- name: Run checks\n")
        .expect("parallel checks step");
    assert!(
        install < checks,
        "the SDK documentation's dependencies install first"
    );
    assert!(typescript.contains("check 'Check SDK Documentation' 'packages/sdk-docs'"));
    assert!(typescript.contains("check 'Check Code Mode SDK' 'packages/code-mode-sdk'"));
}

#[test]
fn typecheck_compiles_no_rust() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    // The Nix seed's cache shares sccache's name; that's not a compile.
    let typescript =
        job(&yaml, "typescript", "generated-code").replace("seed-cache: sccache-ci", "");
    for rust in ["gen-api", "cargo", "sccache", "just gen-"] {
        assert!(
            !typescript.contains(rust),
            "generated code is checked in its own job, so Typecheck must not run `{rust}`: {typescript}"
        );
    }
    assert!(
        typescript.contains("should_run == 'true'") && !typescript.contains("codegen_changed"),
        "a Rust-only change does not start Typecheck: {typescript}"
    );
}

/// The OpenAPI clients, specta types, and SDK all come from
/// workspace binaries, so one job builds them once and checks all three.
#[test]
fn generated_code_checks_every_rust_generated_artifact_in_one_job() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let generated = job(&yaml, "generated-code", "biome-check");
    // Specta runs last: its `cargo run -p` builds resolve features per
    // package and would otherwise make the schema build recompile.
    let order = [
        "- name: Build schema binaries",
        "run: bun run gen-api -- --check",
        "bun run sync-specs",
        "git status --porcelain -- packages/sdk",
        "just gen-agent-fold-types",
        "just gen-database-sql-types",
        "just gen-dynamic-ui-types",
        "just gen-agent-review-types",
        "just gen-pptx-engine-types",
    ];
    let positions: Vec<usize> = order
        .iter()
        .map(|needle| {
            generated
                .lines()
                .position(|line| line.trim() == *needle)
                .unwrap_or_else(|| panic!("missing `{needle}`: {generated}"))
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "the binaries build first, then each artifact is checked: {generated}"
    );
    let sdk = generated
        .split("name: Regenerate SDK code")
        .nth(1)
        .and_then(|rest| rest.split("- name:").next())
        .expect("SDK regeneration step");
    assert!(
        !sdk.contains("gen-api") && !sdk.contains("update-generated"),
        "the SDK reuses the specs gen-api wrote instead of rerunning it: {sdk}"
    );
    assert!(
        generated.contains("nsc cache sccache setup --cache_name web-ci"),
        "the build uses the shared web-ci remote sccache: {generated}"
    );
}

/// The checkout is dated for the kept `target` directory before anything
/// builds (`cargo_target_reuse.ts`). Any other job on its cache tag would replace the volume with a `target` that never saw
/// this job's build, so the tag and the mount belong to this job alone.
#[test]
fn generated_code_alone_keeps_a_cargo_target() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let generated = job(&yaml, "generated-code", "biome-check");
    let position = |needle: &str| {
        generated
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` in generated-code: {generated}"))
    };
    assert!(position("Reuse the kept cargo target") < position("SQLX_OFFLINE=true cargo build"));

    for workflow in crate::workflows::WORKFLOWS {
        let rendered = (workflow.render_yaml)().expect("workflow renders");
        let root: serde_yaml::Value = serde_yaml::from_str(&rendered).expect("workflow parses");
        for (id, job) in root["jobs"].as_mapping().expect("jobs") {
            let id = id.as_str().unwrap_or_default();
            let text = serde_yaml::to_string(job).expect("job serializes");
            let owner = workflow.file_name == "web-app-check-main.yml" && id == "generated-code";
            assert_eq!(
                text.contains(vars::WEB_CODEGEN_CACHE_TAG),
                owner,
                "{} job {id}: only generated-code runs on its cache tag",
                workflow.file_name
            );
            if workflow.file_name == "web-app-check-main.yml" {
                assert_eq!(
                    text.contains(&vars::cargo_target_volume_dir()),
                    owner,
                    "web job {id}: only generated-code mounts a cargo target"
                );
            }
        }
    }
}

/// Debug info only slows the throwaway generator build. Set at job level so
/// every cargo call in the job shares the profile and reuses one build.
#[test]
fn generated_code_builds_without_debug_info_for_every_step() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let generated = job(&yaml, "generated-code", "biome-check");
    let (header, steps) = generated
        .split_once("\n    steps:\n")
        .expect("job header, then steps");
    assert!(
        header.contains("CARGO_PROFILE_DEV_DEBUG: '0'"),
        "the job env turns debug info off: {header}"
    );
    assert!(
        header.contains("RUSTFLAGS: -C link-arg=-fuse-ld=mold"),
        "the job links with mold like the Rust jobs: {header}"
    );
    for flag in ["CARGO_PROFILE_DEV_DEBUG", "RUSTFLAGS", "--config"] {
        assert!(
            !steps.contains(flag),
            "no step may override `{flag}`, or its build stops reusing the others: {steps}"
        );
    }
}

#[test]
fn codegen_filter_covers_every_input_of_the_generated_code_job() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let (_, codegen) = filters(&yaml);
    for path in [
        "'apps/web/scripts/generate-api-schema.ts'",
        "'apps/web/scripts/services.ts'",
        "'packages/sdk/**'",
        "'apps/docs/**'",
    ] {
        assert!(
            codegen.contains(path),
            "the code generation filters must include {path}: {codegen}"
        );
    }
    let path_check = job(&yaml, "path-check", "android-native-check");
    for needle in [
        "utoipa|ToSchema|IntoParams|specta|schemars|JsonSchema",
        "-- Cargo.toml Cargo.lock",
        "for revision in HEAD \"$base\"",
        "-- 'crates/*.rs' 'services/*.rs'",
    ] {
        assert!(path_check.contains(needle), "{needle}: {path_check}");
    }
    assert!(
        !path_check.contains("grep -q"),
        "grep -q closes the pipe early, and pipefail reads that as no match: {path_check}"
    );
    let generated = job(&yaml, "generated-code", "biome-check");
    assert!(generated.contains("needs.path-check.outputs.codegen_changed == 'true'"));
}

#[test]
fn should_run_includes_fold_wasm_inputs() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let filters = yaml
        .split("filters: |")
        .nth(1)
        .and_then(|rest| rest.split("id: filter").next())
        .expect("path-check filters");
    let should_run = filters
        .split("api_changed:")
        .next()
        .expect("should_run block");
    assert!(
        should_run.contains("crates/ai/folds/agent_fold/**"),
        "fold wasm source must rebuild the web artifact: {should_run}"
    );
    assert!(
        should_run.contains("crates/ai/sessions/agent_runtime_protocol/**"),
        "fold wasm path dep must rebuild the web artifact: {should_run}"
    );
    assert!(
        should_run.contains("crates/databases/database_sql/database_sql_engine/**"),
        "SQL engine wasm source must rebuild the web artifact: {should_run}"
    );
    assert!(
        should_run.contains("crates/types/primitives/natural_time/**"),
        "date phrase wasm source must rebuild the web artifact: {should_run}"
    );
}

/// The iOS native tree exempts desktop-only paths by name, but `desktop_update`
/// is not cfg(desktop): its commands and Status type compile into mobile, so a
/// `desktop_` prefix must stay counted while `desktop`, `desktop.*` and
/// `desktop-*` are exempt.
#[test]
fn native_tree_exclude_counts_mobile_compiled_desktop_update() {
    use std::process::Command;

    let script = include_str!("../scripts/ios_native_tree.sh");
    let output = Command::new("bash")
        .arg("-c")
        .arg(format!(
            r#"set -euo pipefail
{script}
printf '%s\n' "$@" | awk '$0 ~ ENVIRON["NATIVE_TREE_EXCLUDE"]'
"#
        ))
        .args([
            "bash",
            "src-tauri/src/desktop.rs",
            "src-tauri/src/desktop/macrod.rs",
            "src-tauri/src/desktop_update/desktop.rs",
            "src-tauri/src/desktop_update/desktop/test.rs",
            "src-tauri/capabilities/desktop.json",
            "desktop-cef/src/main.rs",
            "desktop-release.json",
            "src-tauri/src/desktop_update.rs",
            "src-tauri/src/desktop_update/state.rs",
            "src-tauri/src/lib.rs",
        ])
        .env_remove("BASH_ENV")
        .output()
        .expect("run native tree exclusion");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .collect::<Vec<_>>(),
        [
            "src-tauri/src/desktop.rs",
            "src-tauri/src/desktop/macrod.rs",
            "src-tauri/src/desktop_update/desktop.rs",
            "src-tauri/src/desktop_update/desktop/test.rs",
            "src-tauri/capabilities/desktop.json",
            "desktop-cef/src/main.rs",
            "desktop-release.json",
        ],
    );
}

/// Exercise Git's actual HTTP header handling with and without checkout's
/// persisted credentials and Android's inherited Nix build environment. The
/// local endpoint records the request, then rejects it: repository objects are
/// irrelevant to this transport test.
#[test]
fn native_fetches_send_one_authorization_header() {
    for (source, fetch, persisted, build_environment) in [
        (
            include_str!("../scripts/ios_native_tree.sh"),
            "native_tree_fetch",
            false,
            false,
        ),
        (
            include_str!("../scripts/ios_native_tree.sh"),
            "native_tree_fetch",
            true,
            false,
        ),
        (
            include_str!("../scripts/android_git_fetch.sh"),
            "gh_fetch",
            false,
            false,
        ),
        (
            include_str!("../scripts/android_git_fetch.sh"),
            "gh_fetch",
            true,
            false,
        ),
        (
            include_str!("../scripts/android_git_fetch.sh"),
            "gh_fetch",
            false,
            true,
        ),
        (
            include_str!("../scripts/android_git_fetch.sh"),
            "gh_fetch",
            true,
            true,
        ),
    ] {
        // Keep fixture setup outside the build environment; restore its
        // library path at the fetch boundary, as the release head guard sees it.
        let program = format!(
            r#"set -euo pipefail
build_library_path=${{LD_LIBRARY_PATH-}}
unset LD_LIBRARY_PATH
git init -q
git remote add origin "$TEST_URL"
if [[ "$TEST_PERSISTED" == true ]]; then
  git config "http.${{TEST_URL}}.extraheader" "AUTHORIZATION: basic checkout-token"
fi
{source}
if [[ "$TEST_BUILD_ENVIRONMENT" == true ]]; then
  export LD_LIBRARY_PATH="$build_library_path"
fi
{fetch} HEAD
"#
        );
        assert_eq!(
            steps::test::authorization_sent(
                &program,
                &[
                    ("TEST_BUILD_ENVIRONMENT", &build_environment.to_string()),
                    ("TEST_PERSISTED", &persisted.to_string()),
                ],
            ),
            [steps::test::TEST_TOKEN_AUTHORIZATION],
            "fetch helper: {fetch}; persisted credentials: {persisted}; build environment: {build_environment}"
        );
    }
}

#[test]
fn ios_gate_comment_runs_after_failures_and_only_for_same_repo_prs() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let gate = last_job(&yaml, "ios-native-check");
    assert!(gate.contains("pull-requests: write"));
    assert!(gate.contains(
        "!cancelled() && github.event.pull_request.head.repo.full_name == github.repository"
    ));
    assert!(gate.contains("IOS_GATE_STEPS: ${{ toJSON(steps) }}"));
    for id in ["checkout", "bun", "bump", "credentials", "live"] {
        assert!(gate.contains(&format!("id: {id}")), "missing step id: {id}");
    }
}

#[test]
fn ios_gate_status_and_comment_scenarios() {
    let output = std::process::Command::new("node")
        .arg("--test")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../apps/web/scripts/ios-app-store.test.mjs"
        ))
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/workflows/scripts/ios_native_check_comment.test.cjs"
        ))
        .output()
        .expect("run iOS gate scenarios with Node");
    assert!(
        output.status.success(),
        "iOS gate scenarios failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Heavy checks run sequentially (never overlapping) with `GOMEMLIMIT`, while
/// package checks run in a bounded pool. Every check's output is printed, and
/// any failure fails the step and names the failing check without skipping the
/// remaining checks.
#[test]
fn typecheck_runs_its_checks_together_and_fails_on_any() {
    let run = |heavy: &[(&str, &str, &str)], packages: &[(&str, &str, &str)], max_parallel| {
        let root = tempfile::tempdir().expect("temporary checkout");
        for (_, directory, _) in heavy.iter().chain(packages.iter()) {
            std::fs::create_dir_all(root.path().join(directory)).expect("check directory");
        }
        let output = std::process::Command::new("bash")
            .arg("-eo")
            .arg("pipefail")
            .arg("-c")
            .arg(typecheck_script(heavy, packages, max_parallel))
            .current_dir(root.path())
            .env("RUNNER_TEMP", root.path())
            .output()
            .expect("run the Typecheck script");
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };

    let (passed, log, err) = run(
        &[
            (
                "Check Types",
                "apps/web",
                "mkdir \"$RUNNER_TEMP/heavy.lock\" && echo \"types ok limit=$GOMEMLIMIT\" && rmdir \"$RUNNER_TEMP/heavy.lock\"",
            ),
            (
                "Check Floating Promises",
                ".",
                "mkdir \"$RUNNER_TEMP/heavy.lock\" && echo \"lint ok limit=$GOMEMLIMIT\" && rmdir \"$RUNNER_TEMP/heavy.lock\"",
            ),
        ],
        &[
            ("Check Editing Worker", "services/worker", "echo worker ok"),
            ("Check SDK", "packages/sdk", "echo sdk ok"),
            ("Check Docs", "packages/docs", "echo docs ok"),
        ],
        2,
    );
    assert!(passed, "stdout:\n{log}\nstderr:\n{err}");
    assert!(
        log.contains("::group::Check Types (exit 0)\ntypes ok limit=16GiB\n::endgroup::"),
        "{log}"
    );
    assert!(
        log.contains(
            "::group::Check Floating Promises (exit 0)\nlint ok limit=16GiB\n::endgroup::"
        ),
        "{log}"
    );
    assert!(
        log.contains("worker ok") && log.contains("sdk ok") && log.contains("docs ok"),
        "{log}"
    );

    // A failure in an earlier heavy check still runs later heavy checks and
    // package checks; a failure in a package check also fails the step.
    let (passed, log, err) = run(
        &[
            ("Check Types", "apps/web", "echo types failed; exit 2"),
            ("Check Floating Promises", ".", "echo lint ran"),
        ],
        &[
            ("Check Editing Worker", "services/worker", "echo worker ok"),
            ("Check SDK", "packages/sdk", "echo sdk failed; exit 3"),
        ],
        2,
    );
    assert!(!passed, "stdout:\n{log}\nstderr:\n{err}");
    assert!(
        log.contains("::error::Check Types failed with exit code 2"),
        "{log}"
    );
    assert!(
        log.contains("::error::Check SDK failed with exit code 3"),
        "{log}"
    );
    assert!(
        log.contains("lint ran") && log.contains("worker ok"),
        "{log}"
    );

    // With max_parallel=1, package checks also serialize cleanly and fd 3 is
    // closed inside child commands.
    let (passed, log, err) = run(
        &[],
        &[
            (
                "First",
                "packages/a",
                "! { true >&3; } 2>/dev/null && mkdir \"$RUNNER_TEMP/pkg.lock\" && echo first && rmdir \"$RUNNER_TEMP/pkg.lock\"",
            ),
            (
                "Second",
                "packages/b",
                "mkdir \"$RUNNER_TEMP/pkg.lock\" && echo second && rmdir \"$RUNNER_TEMP/pkg.lock\"",
            ),
        ],
        1,
    );
    assert!(passed, "stdout:\n{log}\nstderr:\n{err}");
    assert!(log.contains("first") && log.contains("second"), "{log}");
}

#[test]
fn every_former_typecheck_step_still_runs() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let typescript = job(&yaml, "typescript", "generated-code");
    for (name, directory, command) in [
        ("Check Types", "apps/web", "bun run type-check"),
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
    ] {
        let line = typescript
            .lines()
            .find(|line| line.contains(&format!("heavy_check '{name}' '{directory}' ")))
            .unwrap_or_else(|| {
                panic!("{name} must run in the sequential heavy lane in {directory}: {typescript}")
            });
        assert!(
            line.contains(command),
            "{name} must run `{command}`: {line}"
        );
    }
    for (name, directory, command) in [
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
            "Boot Lexical Service Bundle",
            "services/lexical_service",
            "bun run smoke:bundle",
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
        (
            "Check Agent Runtime",
            "packages/muppet",
            "bun run typecheck && bun run test",
        ),
        (
            "Check Teammate",
            "packages/teammate",
            "bun run check && ../../tooling/scripts/starter-agent-lock.sh --check",
        ),
        (
            "Check Starter Agent",
            "packages/starter-agent",
            "bun run check",
        ),
    ] {
        let line = typescript
            .lines()
            .find(|line| line.contains(&format!("check '{name}' '{directory}' ")))
            .unwrap_or_else(|| panic!("{name} must run in {directory}: {typescript}"));
        assert!(
            line.contains(command),
            "{name} must run `{command}`: {line}"
        );
    }
    assert!(
        typescript.contains("export GOMEMLIMIT=16GiB"),
        "heavy lane caps Go heap growth on the 32 GiB runner: {typescript}"
    );
}

#[test]
fn path_check_fetches_no_blobs_up_front() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let path_check = job(&yaml, "path-check", "android-native-check");
    assert!(path_check.contains("filter: blob:none"), "{path_check}");
    assert!(
        path_check.contains("sparse-checkout: .github"),
        "{path_check}"
    );
}

/// Every web check restores the Nix seed; only the preview build, which holds
/// AWS credentials, doesn't (`web_preview`).
#[test]
fn web_jobs_restore_the_nix_seed() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    for (id, next) in [
        ("typescript", "generated-code"),
        ("generated-code", "biome-check"),
        ("biome-check", "test-changed"),
        ("test-changed", "ios-native-check"),
    ] {
        let job = job(&yaml, id, next);
        assert!(
            job.contains("seed-cache: sccache-ci"),
            "{id} restores the Nix seed: {job}"
        );
    }
    assert!(!yaml.contains("aws-access-key-id"), "{yaml}");
}

/// Namespace keeps a tag's volume on the nodes that ran its jobs, so a tag
/// with one job per run is missing from many nodes: on `web-ci-vitest`, about
/// one `Test (changed files)` run in five started from an empty volume. Every
/// web PR check shares `web-ci`, except generated-code, whose kept cargo
/// target needs a volume of its own (`generated_code_alone_keeps_a_cargo_target`).
#[test]
fn web_checks_share_the_web_ci_volume() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let root: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("workflow parses");
    for (id, job) in root["jobs"].as_mapping().expect("jobs") {
        let id = id.as_str().expect("job id");
        let runs_on = job["runs-on"].as_str().expect("runs-on is one label");
        let tag = runs_on
            .split_once("overrides.cache-tag=")
            .map(|(_, tag)| tag);
        let expected = match id {
            "generated-code" => Some(vars::WEB_CODEGEN_CACHE_TAG),
            "typescript" | "biome-check" | "test-changed" => Some(vars::WEB_CI_CACHE_TAG),
            // Path filters and native checks mount no cache volume.
            "path-check" | "android-native-check" | "ios-native-check" => None,
            other => panic!("new web job {other}: give it the web-ci tag here and in its runs_on"),
        };
        assert_eq!(tag, expected, "web job {id} runs on {runs_on}");
    }
}

/// The empty-volume fallback for wasm packages needs the remote cache's
/// credentials before the builds, and the Vitest run gets no token, no remote
/// WebDAV sccache config, nor a running sccache server that holds it, while
/// still reading the local volume WASM cache.
#[test]
fn changed_tests_restore_wasm_from_the_http_cache_without_exposing_the_token() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let job = job(&yaml, "test-changed", "ios-native-check");
    let position = |needle: &str| {
        job.find(needle)
            .unwrap_or_else(|| panic!("`{needle}` in test-changed: {job}"))
    };
    assert!(position("Configure Namespace remote sccache") < position("Build agent-fold WASM"));
    assert_eq!(job.matches("WASM_PKG_HTTP_CACHE: '1'").count(), 2, "{job}");
    assert!(position("Build natural-time WASM") < position("Drop the remote cache token"));
    assert!(position("Drop the remote cache token") < position("Test changed files"));
    let drop = &job[position("Drop the remote cache token")..position("Test changed files")];
    for var in [
        "SCCACHE_WEBDAV_TOKEN",
        "SCCACHE_WEBDAV_ENDPOINT",
        "SCCACHE_WEBDAV_KEY_PREFIX",
        "SCCACHE_CONF",
        "RUSTC_WRAPPER",
    ] {
        assert!(
            drop.contains(&format!(r#"echo "{var}=""#)),
            "must clear {var} in GITHUB_ENV: {drop}"
        );
    }
    assert!(
        drop.contains("unset SCCACHE_WEBDAV_TOKEN SCCACHE_WEBDAV_ENDPOINT SCCACHE_WEBDAV_KEY_PREFIX SCCACHE_CONF RUSTC_WRAPPER"),
        "must unset remote cache vars and RUSTC_WRAPPER in BASH_ENV: {drop}"
    );
    assert!(drop.contains("sccache --stop-server || true"), "{drop}");

    let test_step = &job[position("Test changed files")..position("Teardown Nix")];
    assert!(
        test_step.contains(&format!("WASM_PKG_CACHE_DIR: {}", vars::WASM_PKG_CACHE_DIR)),
        "Test changed files must reuse the local volume WASM cache: {test_step}"
    );
    assert!(
        !test_step.contains("WASM_PKG_HTTP_CACHE"),
        "Test changed files must not enable HTTP WASM cache after dropping token: {test_step}"
    );

    // Exercise the drop step's actual script against a fake GITHUB_ENV,
    // Nix BASH_ENV (that re-exports RUSTC_WRAPPER), and sccache.toml, then
    // verify a child bash step sees all five variables completely unset.
    let dir = tempfile::tempdir().expect("tempdir");
    let github_env = dir.path().join("github_env");
    let bash_env = dir.path().join("nix-dev-env");
    let sccache_conf = dir.path().join("sccache.toml");
    std::fs::write(&github_env, "").expect("github_env");
    std::fs::write(
        &bash_env,
        "export RUSTC_WRAPPER=/nix/store/fake/bin/sccache\n",
    )
    .expect("bash_env");
    std::fs::write(&sccache_conf, "server_startup_timeout_ms = 60000\n").expect("sccache_conf");

    let drop_script = drop_remote_cache_token()
        .value
        .run
        .expect("drop step script");
    let status = std::process::Command::new("bash")
        .arg("-eo")
        .arg("pipefail")
        .arg("-c")
        .arg(&drop_script)
        .env("GITHUB_ENV", &github_env)
        .env("BASH_ENV", &bash_env)
        .env("RUNNER_TEMP", dir.path())
        .env("SCCACHE_WEBDAV_TOKEN", "secret-token")
        .env("SCCACHE_WEBDAV_ENDPOINT", "https://cache.invalid")
        .env("SCCACHE_WEBDAV_KEY_PREFIX", "web-ci")
        .env("SCCACHE_CONF", &sccache_conf)
        .output()
        .expect("run drop_remote_cache_token");
    assert!(
        status.status.success(),
        "drop step failed: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert!(!sccache_conf.exists(), "sccache.toml should be removed");

    let env_contents = std::fs::read_to_string(&github_env).expect("read github_env");
    let mut next_step = std::process::Command::new("bash");
    next_step
        .arg("-eo")
        .arg("pipefail")
        .arg("-c")
        .arg(indoc::indoc! {r#"
            for var in SCCACHE_WEBDAV_TOKEN SCCACHE_WEBDAV_ENDPOINT SCCACHE_WEBDAV_KEY_PREFIX SCCACHE_CONF RUSTC_WRAPPER; do
              if [ -n "${!var+x}" ]; then
                echo "still set: $var=${!var}" >&2
                exit 1
              fi
            done
        "#})
        .env("BASH_ENV", &bash_env)
        .env("SCCACHE_WEBDAV_TOKEN", "secret-token")
        .env("SCCACHE_WEBDAV_ENDPOINT", "https://cache.invalid")
        .env("SCCACHE_WEBDAV_KEY_PREFIX", "web-ci")
        .env("SCCACHE_CONF", &sccache_conf);
    for line in env_contents.lines() {
        if let Some((key, value)) = line.split_once('=') {
            next_step.env(key, value);
        }
    }
    let verified = next_step.output().expect("run child step");
    assert!(
        verified.status.success(),
        "child step still saw remote sccache env: {}",
        String::from_utf8_lossy(&verified.stderr)
    );
}

/// Typecheck and Biome build no wasm, so a manifest or toolchain change alone
/// starts neither; the suites that build wasm still start on it.
#[test]
fn static_checks_skip_rust_manifest_changes() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let filters = yaml
        .split("filters: |")
        .nth(1)
        .and_then(|rest| rest.split("id: filter").next())
        .expect("path-check filters");
    let (should_run, rest) = filters
        .split_once("static_should_run:")
        .expect("should_run, then static_should_run");
    let (static_should_run, _) = rest.split_once("codegen_inputs:").expect("static block");
    for manifest in ["'Cargo.toml'", "'Cargo.lock'", "'rust-toolchain.toml'"] {
        assert!(should_run.contains(manifest), "{manifest}: {should_run}");
        assert!(
            !static_should_run.contains(manifest),
            "{manifest}: {static_should_run}"
        );
    }
    for path in [
        "'apps/web/**'",
        "'crates/ai/folds/agent_fold/**'",
        "'crates/ai/sessions/agent_harness/core/sandbox_sizes.json'",
        "'packages/sdk/**'",
        "'.github/actions/setup-reqs-web/**'",
    ] {
        assert!(
            static_should_run.contains(path),
            "{path}: {static_should_run}"
        );
    }
    for (id, next) in [
        ("typescript", "generated-code"),
        ("biome-check", "ios-native-check"),
    ] {
        assert!(
            job(&yaml, id, next).contains("needs.path-check.outputs.static_should_run == 'true'"),
            "{id}"
        );
    }
}

/// The import cycle lint runs in Biome Check, over both packages.
#[test]
fn biome_check_runs_the_import_cycle_lint() {
    let yaml = web_app_check_main().to_string().expect("workflow yaml");
    let biome = job(&yaml, "biome-check", "test");
    assert_eq!(
        biome
            .matches(
                "biome lint --changed --no-errors-on-unmatched --only=suspicious/noImportCycles"
            )
            .count(),
        2,
        "{biome}"
    );
    assert!(!yaml.contains("\n  cycles:\n"), "{yaml}");
}

/// Runs the schema detection step in a blobless clone, as path-check checks
/// out. `files` are written in a commit on top of a base commit. With
/// `break_blobs`, origin loses those files' blobs, so fetching them fails.
fn detect_schema_changes_in_blobless_clone(
    files: &[(&str, &str)],
    break_blobs: bool,
) -> (bool, String) {
    use std::process::Command;

    let root = tempfile::tempdir().expect("temporary directory");
    let git = |dir: &std::path::Path, args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };

    let source = root.path().join("source");
    std::fs::create_dir_all(source.join("crates/server/src")).expect("source tree");
    git(&source, &["init", "-q"]);
    std::fs::write(source.join("Cargo.toml"), "[workspace]\n").expect("manifest");
    std::fs::write(
        source.join("crates/server/src/lib.rs"),
        "pub fn serve() {}\n",
    )
    .expect("lib");
    git(&source, &["add", "-A"]);
    git(&source, &["commit", "-q", "-m", "base"]);
    for (path, contents) in files {
        let path = source.join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("file directory");
        std::fs::write(path, contents).expect("changed file");
    }
    git(&source, &["add", "-A"]);
    git(&source, &["commit", "-q", "-m", "change"]);

    let origin = root.path().join("origin.git");
    git(
        root.path(),
        &[
            "clone",
            "-q",
            "--bare",
            source.to_str().expect("path"),
            origin.to_str().expect("path"),
        ],
    );
    git(&origin, &["config", "uploadpack.allowFilter", "true"]);
    git(
        &origin,
        &["config", "uploadpack.allowAnySHA1InWant", "true"],
    );
    let url = format!("file://{}", origin.display());
    let checkout = root.path().join("checkout");
    git(
        root.path(),
        &[
            "clone",
            "-q",
            "--filter=blob:none",
            "--no-checkout",
            "--depth=1",
            &url,
            checkout.to_str().expect("path"),
        ],
    );
    if break_blobs {
        for (path, _) in files {
            let blob = git(&origin, &["rev-parse", &format!("HEAD:{path}")]);
            std::fs::remove_file(origin.join("objects").join(&blob[..2]).join(&blob[2..]))
                .expect("remove the blob from origin");
        }
    }

    let output_file = root.path().join("github_output");
    let output = Command::new("bash")
        .arg("-c")
        .arg(DETECT_SCHEMA_CHANGES)
        .current_dir(&checkout)
        .env("CODEGEN_INPUTS", "false")
        .env("GITHUB_OUTPUT", &output_file)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("run schema detection");
    let outputs = std::fs::read_to_string(&output_file).unwrap_or_default();
    (
        output.status.success(),
        format!(
            "{outputs}{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

#[test]
fn schema_detection_reads_blobs_on_demand_and_fails_when_it_cannot() {
    let schema_file = [(
        "crates/server/src/api.rs",
        "#[derive(utoipa::ToSchema)]\npub struct Reply;\n",
    )];

    let (passed, log) = detect_schema_changes_in_blobless_clone(&schema_file, false);
    assert!(
        passed && log.contains("codegen_changed=true"),
        "a new file naming a schema item: {log}"
    );

    let (passed, log) = detect_schema_changes_in_blobless_clone(
        &[("crates/server/src/lib.rs", "pub fn serve() { listen() }\n")],
        false,
    );
    assert!(
        passed && log.contains("codegen_changed=false"),
        "no schema item: {log}"
    );

    let (passed, log) = detect_schema_changes_in_blobless_clone(
        &[(
            "Cargo.toml",
            "[workspace]\n[workspace.dependencies]\nutoipa = \"5\"\n",
        )],
        false,
    );
    assert!(
        passed && log.contains("codegen_changed=true"),
        "a schema crate's version: {log}"
    );

    let (passed, log) = detect_schema_changes_in_blobless_clone(&schema_file, true);
    assert!(
        !passed && !log.contains("codegen_changed="),
        "a failed blob fetch must fail the step: {log}"
    );
}

#[test]
fn cargo_target_reuse_scenarios() {
    let output = std::process::Command::new("node")
        .args(["--test", "cargo_target_reuse.test.ts"])
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/workflows/scripts"
        ))
        .env_remove("BASH_ENV")
        .output()
        .expect("run the cargo target reuse scenarios with Node");
    assert!(
        output.status.success(),
        "cargo target reuse scenarios failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
