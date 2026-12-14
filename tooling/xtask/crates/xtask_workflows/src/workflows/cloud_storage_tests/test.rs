use std::path::Path;
use std::process::Command;

use super::*;

fn workflow() -> serde_yaml::Value {
    let yaml = cloud_storage_tests().to_string().expect("workflow yaml");
    serde_yaml::from_str(&yaml).expect("workflow parses")
}

/// A push compares with the commit `main` last passed at; with none, the
/// filter is skipped and every package is tested.
#[test]
fn path_check_compares_with_the_last_pass() {
    let workflow = workflow();
    let path_check = &workflow["jobs"]["path-check"];
    assert_eq!(
        path_check["outputs"]["should_run"],
        "${{ (inputs.base == '' || steps.filter.outputs.should_run == 'true' || steps.filter.outputs.suite_changed == 'true') && 'true' || 'false' }}"
    );
    let steps = path_check["steps"].as_sequence().expect("steps");
    // Every blob: the package selection checks the base out when a manifest
    // changed, and the checkout keeps no credential to fetch one later.
    let checkout = &steps[0]["with"];
    assert_eq!(checkout["fetch-depth"], "0");
    assert!(checkout["filter"].is_null(), "{checkout:?}");
    assert_eq!(checkout["persist-credentials"], "false");
    let filter = steps
        .iter()
        .find(|step| step["id"] == "filter")
        .expect("filter step");
    assert_eq!(filter["if"], "!(inputs.base == '')");
    assert_eq!(filter["with"]["base"], "${{ inputs.base }}");
    assert_eq!(filter["with"]["ref"], "${{ github.sha }}");
    let changed = steps
        .iter()
        .find(|step| step["name"] == "compute changed files")
        .expect("changed files step");
    assert_eq!(changed["env"]["MAIN_TESTS_BASE"], "${{ inputs.base }}");
}

/// The test job keeps each nextest run's JUnit report for the alert, even
/// when the suite fails, never one an earlier job left on the volume, and
/// reads no secret.
#[test]
fn test_job_uploads_its_junit_reports_and_reads_no_secret() {
    let workflow = workflow();
    let test = serde_yaml::to_string(&workflow["jobs"]["test"]).expect("test job");
    assert!(test.contains("NEXTEST_PROFILE: ci"), "{test}");
    assert!(
        test.contains("name: main-tests-report-cloud-storage")
            && test.contains("if-no-files-found: ignore"),
        "{test}"
    );
    let names: Vec<&str> = workflow["jobs"]["test"]["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .filter_map(|step| step["name"].as_str())
        .collect();
    let at = |name: &str| {
        names
            .iter()
            .position(|each| *each == name)
            .unwrap_or_else(|| panic!("{name}: {names:?}"))
    };
    assert!(at("Clear the last JUnit report") < at("run tests"));
    assert!(at("run tests") < at("Keep the nextest JUnit report"));
    assert!(
        at("Test Deno sandbox and authenticated SDK execution") < at("Keep the deno JUnit report")
    );
    assert!(at("Test content search against OpenSearch") < at("Keep the opensearch JUnit report"));
    let yaml = cloud_storage_tests().to_string().expect("workflow yaml");
    assert!(!yaml.contains("${{ secrets."), "{yaml}");
}

/// On `main`, no cache a pull request job writes reaches the suite: its own
/// runner volume and remote sccache, code-mode assets built on that volume,
/// a selector built from the tested tree, and no Nix seed. A run by hand on
/// another branch uses the pull requests' caches.
#[test]
fn test_job_reads_no_cache_a_pull_request_writes() {
    use crate::workflows::vars;
    let workflow = workflow();
    let tag = format!(
        "cache-tag={}",
        vars::on_main_or(vars::MAIN_TESTS_CACHE_TAG, vars::CI_CACHE_TAG)
    );
    assert_eq!(
        tag,
        "cache-tag=${{ inputs.main_caches == 'true' && 'main-tests-rust' || 'rust-ci' }}"
    );
    for id in ["path-check", "test"] {
        let job = serde_yaml::to_string(&workflow["jobs"][id]).expect("job");
        assert!(job.contains(&tag), "{id}: {job}");
        assert!(!job.contains("seed-cache"), "{id}: {job}");
    }
    let path_check = serde_yaml::to_string(&workflow["jobs"]["path-check"]).expect("job");
    assert!(!path_check.contains("nsc cache sccache"), "{path_check}");
    let test = &workflow["jobs"]["test"];
    let step = |name: &str| {
        test["steps"]
            .as_sequence()
            .expect("steps")
            .iter()
            .find(|step| step["name"] == name)
            .unwrap_or_else(|| panic!("no step {name}"))
            .clone()
    };
    assert_eq!(
        step("Configure Namespace remote sccache")["env"]["NAMESPACE_SCCACHE_NAME"],
        vars::on_main_or(vars::MAIN_TESTS_CACHE_TAG, vars::CI_SCCACHE_NAME).as_str()
    );
    assert_eq!(
        step("Build code-mode assets")["env"]["CODE_MODE_ASSETS_LOCAL"],
        vars::on_main_or("true", "").as_str()
    );
}

/// A change to how `Main Tests` runs the suite runs all of it.
#[test]
fn a_change_to_the_suite_runs_all_of_it() {
    let workflow = workflow();
    let path_check = &workflow["jobs"]["path-check"];
    let steps = path_check["steps"].as_sequence().expect("steps");
    let filter = steps
        .iter()
        .find(|step| step["id"] == "filter")
        .expect("filter step");
    assert!(
        filter["with"]["filters"].as_str().expect("filters").ends_with(
            "suite_changed:\n  - '.github/workflows/main_tests.yml'\n  - '.github/workflows/train_rust.yml'\n  - '.github/workflows/cloud_storage_tests.yml'\n  - '.github/actions/**'\n  - 'tooling/xtask/crates/xtask_workflows/**'\n"
        ),
        "{filter:?}"
    );
    let selector = steps
        .iter()
        .find(|step| step["id"] == "nextest-filter")
        .expect("selector step");
    assert_eq!(
        selector["env"]["SUITE_CHANGED"],
        "${{ steps.filter.outputs.suite_changed }}"
    );
}

/// Each report is kept only once the run that writes it ran, and a report
/// an earlier job left is cleared before anything can fail.
#[test]
fn reports_are_kept_only_after_their_run() {
    let workflow = workflow();
    let steps = workflow["jobs"]["test"]["steps"]
        .as_sequence()
        .expect("steps")
        .clone();
    let at = |name: &str| {
        steps
            .iter()
            .position(|step| step["name"] == name)
            .unwrap_or_else(|| panic!("no step {name}"))
    };
    assert!(at("Clear the last JUnit report") < at("Setup Nix"));
    for name in ["nextest", "deno", "opensearch"] {
        let keep = &steps[at(&format!("Keep the {name} JUnit report"))];
        assert_eq!(
            keep["if"],
            format!("always() && steps.{name}.outcome != 'skipped'")
        );
    }
}

/// The Deno and content search runs go on after the workspace run fails, so a
/// failure there doesn't hide theirs from the alert, but not when the setup
/// before it failed, and each runs only once its own setup succeeded.
#[test]
fn later_runs_go_on_after_a_workspace_failure() {
    let workflow = workflow();
    let steps = workflow["jobs"]["test"]["steps"]
        .as_sequence()
        .expect("steps");
    let step = |name: &str| {
        steps
            .iter()
            .find(|step| step["name"] == name)
            .unwrap_or_else(|| panic!("no step {name}"))
    };
    for (setup, id, run) in [
        (
            "Set up code execution runtime",
            "deno_setup",
            "Test Deno sandbox and authenticated SDK execution",
        ),
        (
            "create the search indices",
            "opensearch_setup",
            "Test content search against OpenSearch",
        ),
    ] {
        let setup = step(setup);
        assert_eq!(setup["id"], id);
        let condition = setup["if"].as_str().expect("condition");
        assert!(
            condition.starts_with("!cancelled() && steps.nextest.outcome != 'skipped' && ("),
            "{id}: {condition}"
        );
        assert_eq!(
            step(run)["if"],
            format!("!cancelled() && steps.{id}.outcome == 'success'")
        );
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Runs `compute_changed_files.sh` in `dir` with `MAIN_TESTS_BASE` set to
/// `base` and returns the changed files it lists.
fn changed_files(dir: &Path, base: &str, head: &str) -> String {
    let out_dir = tempfile::tempdir().expect("temp dir");
    let script = include_str!("../scripts/compute_changed_files.sh")
        .replace("/tmp/", &format!("{}/", out_dir.path().display()));
    let run = Command::new("bash")
        .arg("-c")
        .arg(script)
        .current_dir(dir)
        .env("MAIN_TESTS_BASE", base)
        .env("GITHUB_SHA", head)
        .env_remove("GITHUB_BASE_REF")
        .output()
        .expect("script runs");
    assert!(run.status.success(), "{run:?}");
    std::fs::read_to_string(out_dir.path().join("changed-files")).expect("changed files")
}

/// Every commit since the last pass counts, not just the pushed one.
#[test]
fn changed_files_span_every_commit_since_the_last_pass() {
    let repo = tempfile::tempdir().expect("repo");
    let dir = repo.path();
    git(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("a"), "1").expect("a");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "passed"]);
    let passed = git(dir, &["rev-parse", "HEAD"]);
    for file in ["b", "c"] {
        std::fs::write(dir.join(file), "1").expect(file);
        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", file]);
    }
    let head = git(dir, &["rev-parse", "HEAD"]);
    assert_eq!(changed_files(dir, &passed, &head), "b\nc\n");
    assert_eq!(
        changed_files(dir, "", &head),
        "",
        "no base: an empty list, which tests everything"
    );
}
