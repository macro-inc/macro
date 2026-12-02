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
        "${{ (inputs.base == '' || steps.filter.outputs.should_run == 'true') && 'true' || 'false' }}"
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

/// No cache a pull request job writes reaches the suite: its own runner
/// volume, and no Nix seed.
#[test]
fn test_job_reads_no_cache_a_pull_request_writes() {
    let workflow = workflow();
    let tag = format!("cache-tag={}", crate::workflows::vars::MAIN_TESTS_CACHE_TAG);
    for id in ["path-check", "test"] {
        let job = serde_yaml::to_string(&workflow["jobs"][id]).expect("job");
        assert!(job.contains(&tag), "{id}: {job}");
        assert!(!job.contains("seed-cache"), "{id}: {job}");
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
