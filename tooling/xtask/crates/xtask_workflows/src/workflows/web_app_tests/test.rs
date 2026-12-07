use super::*;
use crate::workflows::vars;
use crate::workflows::web_app_check_main::TEST_SHARDS;

/// A job's rendered YAML, from its id up to the next job's id.
fn job<'a>(yaml: &'a str, id: &str, next_id: &str) -> &'a str {
    yaml.split(&format!("\n  {id}:\n"))
        .nth(1)
        .and_then(|rest| rest.split(&format!("\n  {next_id}:\n")).next())
        .unwrap_or_else(|| panic!("{id} job"))
}

/// The suites reuse wasm packages from their own volume only, never from the
/// HTTP cache pull request jobs write.
#[test]
fn every_step_that_reuses_wasm_packages_reads_only_its_volume() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let package_cache = format!("WASM_PKG_CACHE_DIR: {}", vars::WASM_PKG_CACHE_DIR);
    assert!(yaml.contains(&package_cache), "{yaml}");
    assert!(!yaml.contains("WASM_PKG_HTTP_CACHE"), "{yaml}");
}

#[test]
fn test_jobs_read_no_cache_a_pull_request_writes_and_no_secret() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let tag = format!(
        "cache-tag={}",
        vars::on_main_or(vars::MAIN_TESTS_WEB_CACHE_TAG, vars::WEB_CI_CACHE_TAG)
    );
    let sccache = format!(
        "NAMESPACE_SCCACHE_NAME: {}",
        vars::on_main_or(vars::MAIN_TESTS_WEB_CACHE_TAG, vars::WEB_SCCACHE_NAME)
    );
    let browser = &yaml[yaml.find("\n  browser:\n").expect("browser job")..];
    assert!(!browser.contains("seed-cache"), "{browser}");
    assert!(browser.contains(&tag), "{browser}");
    assert!(browser.contains(&sccache), "{browser}");
    assert!(!yaml.contains("--cache_name web-ci"), "{yaml}");
    assert!(
        !yaml.contains(&format!("cache-tag={}", vars::WEB_CI_CACHE_TAG)),
        "no job uses the PR checks' volume: {yaml}"
    );
    for (id, next) in [("test", "functional"), ("functional", "browser")] {
        let job = job(&yaml, id, next);
        assert!(!job.contains("seed-cache"), "{id}: {job}");
        assert!(job.contains(&tag), "{id} keeps its own volume: {job}");
        assert!(job.contains(&sccache), "{id} keeps its own sccache: {job}");
        assert!(
            job.contains("needs.path-check.outputs.should_run == 'true'"),
            "{id} runs when the suites' inputs changed: {job}"
        );
    }
    assert!(
        !yaml.contains("${{ secrets."),
        "the suites read no secret: {yaml}"
    );
}

/// A push tests the changes since `main` last passed; with no such commit
/// (the nightly sweep, a run by hand) every suite runs.
#[test]
fn suites_run_over_the_changes_since_the_last_pass() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let path_check = job(&yaml, "path-check", "test");
    for output in [
        "should_run",
        "i18n_changed",
        "database_grid_changed",
        "calendar_details_changed",
        "agent_screen_changed",
        "pptx_changed",
    ] {
        let expected = format!(
            "{output}: ${{{{ (inputs.base == '' || steps.filter.outputs.suite_changed == 'true' || steps.filter.outputs.{output} == 'true') && 'true' || 'false' }}}}"
        );
        assert!(path_check.contains(&expected), "{expected}: {path_check}");
    }
    assert!(
        path_check.contains("base: ${{ inputs.base }}")
            && path_check.contains("ref: ${{ github.sha }}")
            && path_check.contains("fetch-depth: '0'"),
        "the filter compares the pushed commit with the last pass: {path_check}"
    );
    assert!(
        path_check.contains(r#"if: '!(inputs.base == '''')'"#),
        "no filter without a commit to compare with: {path_check}"
    );
    // A change to how the suites run runs every suite.
    for path in [
        "suite_changed:",
        "- '.github/workflows/web-app-tests.yml'",
        "- '.github/workflows/main_tests.yml'",
        "- 'tooling/xtask/crates/xtask_workflows/**'",
    ] {
        assert!(path_check.contains(path), "{path}: {path_check}");
    }
}

/// Each shard keeps a JUnit report for the alert to name the failed tests.
#[test]
fn test_shards_upload_their_junit_reports() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let test = job(&yaml, "test", "functional");
    assert!(
        test.contains(r#"--reporter=junit --outputFile.junit="$JUNIT""#),
        "{test}"
    );
    assert!(
        test.contains("name: main-tests-report-web-${{ matrix.shard }}")
            && test.contains("if: always()")
            && test.contains("if-no-files-found: ignore"),
        "{test}"
    );
}

/// The Test legs, up to the next job.
fn test_job(yaml: &str) -> &str {
    let start = yaml
        .find(&format!(
            "name: Test (${{{{ matrix.shard }}}}/{TEST_SHARDS})"
        ))
        .expect("Test job");
    let end = yaml[start..]
        .find("name: Functional Tests\n")
        .map_or(yaml.len(), |offset| start + offset);
    &yaml[start..end]
}

fn browser_job(yaml: &str) -> &str {
    let start = yaml
        .find("name: Browser Tests\n")
        .expect("Browser Tests job");
    let end = yaml[start..]
        .find("\n  pptx-browser:\n")
        .map_or(yaml.len(), |offset| start + offset);
    &yaml[start..end]
}

/// The browser job's step named `name`.
fn browser_step(yaml: &str, name: &str) -> serde_yaml::Value {
    let workflow: serde_yaml::Value = serde_yaml::from_str(yaml).expect("workflow parses");
    workflow["jobs"]["browser"]["steps"]
        .as_sequence()
        .expect("browser steps")
        .iter()
        .find(|step| step["name"] == name)
        .unwrap_or_else(|| panic!("no step {name}"))
        .clone()
}

fn functional_job(yaml: &str) -> &str {
    let start = yaml
        .find("name: Functional Tests\n")
        .expect("Functional Tests job");
    let end = yaml[start..]
        .find("name: Browser Tests\n")
        .map_or(yaml.len(), |offset| start + offset);
    &yaml[start..end]
}

#[test]
fn test_job_shards_vitest_after_building_its_wasm() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let test_job = test_job(&yaml);
    let vitest = test_job
        .find(r#"bun run test --shard="${SHARD}/${SHARDS}""#)
        .expect("vitest step runs one shard");
    for build in ["just build-agent-fold-wasm", "just build-natural-time-wasm"] {
        let wasm = test_job
            .find(build)
            .unwrap_or_else(|| panic!("{build} runs before the test setup hook"));
        assert!(wasm < vitest, "cold WASM compilation precedes Vitest");
    }
    assert!(
        test_job.contains("fail-fast: false"),
        "a failing shard must not hide the others' failures: {test_job}"
    );
    assert!(
        test_job.contains(&format!("WASM_PKG_CACHE_DIR: {}", vars::WASM_PKG_CACHE_DIR)),
        "unchanged wasm packages are reused: {test_job}"
    );
}

#[test]
fn browser_suites_build_the_wasm_they_load_first() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let functional = functional_job(&yaml);
    let wasm = functional.find("just build-wasm").expect("wasm packages");
    let suite = functional
        .find("bun run test:functional")
        .expect("functional suite");
    assert!(
        wasm < suite,
        "the bundle imports every package: {functional}"
    );
    assert!(
        functional.contains("playwright: 'true'"),
        "the job installs Playwright's Chromium: {functional}"
    );

    let browser = browser_job(&yaml);
    let wasm = browser
        .find("just build-agent-fold-wasm")
        .expect("agent-fold package");
    for suite in [
        "just test-signup-browser",
        "just test-i18n-browser",
        "just test-database-browser",
        "just test-calendar-details-browser",
    ] {
        let at = browser
            .find(suite)
            .unwrap_or_else(|| panic!("{suite} runs: {browser}"));
        assert!(wasm < at, "{suite} needs the package: {browser}");
    }
    assert!(
        browser.contains("playwright: 'true'"),
        "the job installs Playwright's Chromium: {browser}"
    );
}

/// Each browser suite after the first runs once the shared setup succeeded,
/// even when an earlier suite failed, so one failure doesn't hide the others.
#[test]
fn a_failing_browser_suite_does_not_skip_the_rest() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    assert_eq!(
        browser_step(&yaml, "Build agent-fold WASM for tests")["id"],
        "browser_setup"
    );
    assert!(browser_step(&yaml, "Sign-up Browser Tests")["if"].is_null());
    for name in [
        "Interface Language Browser Tests",
        "Database Grid Browser Tests",
        "Calendar Event Details Browser Tests",
        "Agent Screen Browser Tests",
    ] {
        let step = browser_step(&yaml, name);
        let condition = step["if"].as_str().expect("condition");
        assert!(
            condition.starts_with("!cancelled() && steps.browser_setup.outcome == 'success' && "),
            "{name}: {condition}"
        );
    }
}

/// The event details fixture replaces the calendar query modules with preview
/// adapters, so a change to those modules runs the suite that would show a
/// blank page when an adapter export goes missing.
#[test]
fn calendar_details_browser_tests_run_when_the_replaced_queries_change() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let filters = yaml
        .split("filters: |")
        .nth(1)
        .and_then(|rest| rest.split("id: filter").next())
        .expect("path-check filters");
    let calendar = filters
        .split("calendar_details_changed:")
        .nth(1)
        .expect("calendar_details_changed filter");
    for path in [
        "apps/web/src/features/calendar-view/**",
        "apps/web/src/lib/queries/calendar/**",
    ] {
        assert!(calendar.contains(path), "{path} runs the suite: {calendar}");
    }
    let step = browser_step(&yaml, "Calendar Event Details Browser Tests");
    assert!(
        step["if"].as_str().is_some_and(|condition| condition
            .ends_with("&& needs.path-check.outputs.calendar_details_changed == 'true'"))
            && step["run"]
                .as_str()
                .is_some_and(|run| run.contains("just test-calendar-details-browser")),
        "the step runs the suite when calendar details change: {step:?}"
    );
}

/// The agent screen suite renders the viewer and the agent DM's top bar over
/// stubs of the channel and team queries, so it runs when any of them change.
#[test]
fn agent_screen_browser_tests_run_when_the_viewer_or_dm_header_change() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let filters = yaml
        .split("filters: |")
        .nth(1)
        .and_then(|rest| rest.split("id: filter").next())
        .expect("path-check filters");
    let screen = filters
        .split("agent_screen_changed:")
        .nth(1)
        .expect("agent_screen_changed filter");
    for path in [
        "apps/web/src/features/agent-screen/**",
        "apps/web/src/features/channel/Channel/ChannelDetail.tsx",
        "apps/web/src/features/settings/views/team-agent-dm-status.tsx",
        "apps/web/src/components/app/split-layout/**",
        "apps/web/src/components/ui/components/Dialog.tsx",
        "apps/web/src/lib/core/component/LexicalMarkdown/component/core/LinkWithPreview.tsx",
        "apps/web/src/lib/core/component/LexicalMarkdown/component/core/app-link-opener.ts",
        "apps/web/src/lib/core/signal/unfurl.ts",
        "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx",
        "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx",
        "apps/web/src/lib/core/util/macroAppUrl.ts",
    ] {
        assert!(screen.contains(path), "{path} runs the suite: {screen}");
    }
    let step = browser_step(&yaml, "Agent Screen Browser Tests");
    assert!(
        step["if"].as_str().is_some_and(|condition| condition
            .ends_with("&& needs.path-check.outputs.agent_screen_changed == 'true'"))
            && step["run"]
                .as_str()
                .is_some_and(|run| run.contains("just test-agent-screen-browser")),
        "the step runs the suite when the agent screen changes: {step:?}"
    );
}

#[test]
fn test_job_keeps_vitest_module_cache_on_the_cache_volume() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let test_job = test_job(&yaml);
    let mounted = format!("  {}\n", vars::VITEST_MODULE_CACHE_VOLUME_DIR);
    assert!(
        test_job.contains(&mounted),
        "the cache volume mounts the Vitest module cache: {test_job}"
    );
    assert!(
        test_job.contains(&format!(
            "VITEST_MODULE_CACHE_DIR: {}",
            vars::VITEST_MODULE_CACHE_VOLUME_DIR
        )),
        "vitest writes its module cache to the mounted path: {test_job}"
    );
}

/// The presentation suite builds the engine wasm and the sync Worker through
/// the volume's package cache, then runs, only when its inputs changed.
#[test]
fn pptx_browser_tests_build_their_packages_and_run_when_their_inputs_change() {
    let yaml = web_app_tests().to_string().expect("workflow yaml");
    let filters = yaml
        .split("filters: |")
        .nth(1)
        .and_then(|rest| rest.split("id: filter").next())
        .expect("path-check filters");
    let pptx = filters
        .split("pptx_changed:")
        .nth(1)
        .and_then(|rest| rest.split("suite_changed:").next())
        .expect("pptx_changed filter");
    for path in [
        "apps/web/src/features/block-pptx/**",
        "apps/web/src/lib/core/pptx-engine/**",
        "crates/engines/pptx/pptx_engine/**",
        "crates/engines/pptx/pptx_engine_wasm/**",
        "crates/engines/font_db/**",
        "services/sync_service/**",
        "packages/collaboration/**",
    ] {
        assert!(pptx.contains(path), "{path} runs the suite: {pptx}");
    }
    // A change to the wasm wrapper alone (the suite builds the engine through
    // it) or to the shared font crate must select the suite.
    for changed in [
        "crates/engines/pptx/pptx_engine_wasm/src/lib.rs",
        "crates/engines/font_db/src/woff.rs",
    ] {
        let selected = pptx.lines().any(|line| {
            line.trim()
                .trim_start_matches("- ")
                .trim_matches('\'')
                .strip_suffix("**")
                .is_some_and(|prefix| changed.starts_with(prefix))
        });
        assert!(
            selected,
            "{changed} must run the presentation suite: {pptx}"
        );
    }
    let job = &yaml[yaml.find("\n  pptx-browser:\n").expect("pptx-browser job")..];
    assert!(
        job.contains("if: needs.path-check.outputs.pptx_changed == 'true'"),
        "{job}"
    );
    assert!(
        job.contains(&format!(
            "cache-tag={}",
            vars::on_main_or(vars::MAIN_TESTS_WEB_CACHE_TAG, vars::WEB_CI_CACHE_TAG)
        )),
        "{job}"
    );
    assert!(
        job.contains(&format!("WASM_PKG_CACHE_DIR: {}", vars::WASM_PKG_CACHE_DIR)),
        "unchanged packages are reused: {job}"
    );
    assert!(job.contains("playwright: 'true'"), "{job}");
    let build = job
        .find("just build-pptx-engine-wasm build-sync-worker")
        .expect("package build");
    let suite = job.find("just test-pptx-browser").expect("suite");
    assert!(build < suite, "{job}");
    let decks = job
        .find("git lfs pull --include 'crates/engines/pptx/pptx_engine/tests/corpus/wild/*'")
        .expect("the real-world decks are fetched from LFS");
    assert!(decks < suite, "{job}");
    let deps = job
        .find("bunx playwright install-deps chromium")
        .expect("Chromium's system libraries are installed");
    assert!(deps < suite, "{job}");
    let results = job
        .find("name: pptx-browser-test-results")
        .expect("failed tests' traces are kept");
    assert!(suite < results, "{job}");
}
