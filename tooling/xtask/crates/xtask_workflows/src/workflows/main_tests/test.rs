use std::process::Command;

use super::*;

fn yaml() -> String {
    main_tests().to_string().expect("workflow yaml")
}

fn workflow() -> serde_yaml::Value {
    serde_yaml::from_str(&yaml()).expect("workflow parses")
}

/// Pushes to `main` queue one run at a time, keeping only the newest waiting;
/// a run is never cancelled for a newer push, so every run that starts ends
/// with a verdict.
#[test]
fn runs_after_pushes_to_main_one_at_a_time_nightly_and_by_hand() {
    let workflow = workflow();
    let on = &workflow["on"];
    assert_eq!(on["push"]["branches"][0], "main");
    assert_eq!(on["schedule"][0]["cron"], NIGHTLY);
    assert!(on["workflow_dispatch"].is_mapping(), "{on:?}");
    assert!(on["pull_request"].is_null(), "not a PR check: {on:?}");
    assert_eq!(workflow["concurrency"]["cancel-in-progress"], false);
    assert_eq!(workflow["permissions"]["contents"], "read");
}

/// The filters that decide whether a suite, or a step of it, runs.
const GATING: &[&str] = &[
    "should_run",
    "i18n_changed",
    "database_grid_changed",
    "calendar_details_changed",
    "agent_screen_changed",
];

/// The push paths are a superset of both suites' path filters: a change one
/// suite would test always starts a run.
#[test]
fn push_paths_cover_every_suite_input() {
    let paths: Vec<&str> = MAIN_PATHS.iter().map(|path| path.as_str()).collect();
    let covered = |path: &str| {
        paths.iter().any(|glob| {
            glob.strip_suffix("**")
                .map_or(*glob == path, |dir| path.starts_with(dir))
        })
    };
    let suites = [
        crate::workflows::web_app_tests::web_app_tests(),
        crate::workflows::cloud_storage_tests::cloud_storage_tests(),
    ];
    for suite in suites {
        let yaml = suite.to_string().expect("suite yaml");
        let filters = yaml
            .split("filters: |")
            .nth(1)
            .and_then(|rest| rest.split("\n          base:").next())
            .expect("suite path filter");
        // Only the filters that start a suite or one of its steps.
        let mut gating = false;
        for line in filters.lines() {
            if let Some(key) = line.trim().strip_suffix(':') {
                gating = GATING.contains(&key);
                continue;
            }
            let Some(path) = line.trim().strip_prefix("- ") else {
                continue;
            };
            if !gating {
                continue;
            }
            let path = path.trim_matches('\'').trim_start_matches('!');
            if path.starts_with(".github/workflows/") {
                continue;
            }
            let prefix = path.split('*').next().unwrap_or(path);
            assert!(covered(prefix), "{path} is not a push path");
        }
    }
}

/// Both suites test the changes since the commit the base job finds, and read
/// no secret; the alert follows every job and reads the suites' JUnit reports.
#[test]
fn suites_get_the_last_pass_and_the_alert_follows_them() {
    let workflow = workflow();
    let jobs = &workflow["jobs"];
    for (id, file) in [
        ("web-app", "./.github/workflows/web-app-tests.yml"),
        (
            "cloud-storage",
            "./.github/workflows/cloud_storage_tests.yml",
        ),
    ] {
        let call = &jobs[id];
        assert_eq!(call["uses"], file);
        assert_eq!(call["with"]["base"], "${{ needs.base.outputs.sha }}");
        assert_eq!(
            call["with"]["main_caches"],
            "${{ needs.base.outputs.main_caches }}"
        );
        assert!(call["secrets"].is_null(), "{id} gets no secret: {call:?}");
    }
    let alert = &jobs["email-e2e-alert"];
    let needs: Vec<&str> = alert["needs"]
        .as_sequence()
        .expect("needs")
        .iter()
        .filter_map(|need| need.as_str())
        .collect();
    assert_eq!(needs, ["base", "web-app", "cloud-storage"]);
    let download = &alert["steps"][0];
    assert_eq!(download["with"]["pattern"], REPORTS);
    let decide = serde_yaml::to_string(&alert["steps"][1]).expect("decide step");
    assert!(decide.contains(WHAT_TO_DO), "{decide}");
}

/// The base job reads only runs and commits.
#[test]
fn base_job_reads_only() {
    let workflow = workflow();
    let base = &workflow["jobs"]["base"];
    assert_eq!(base["permissions"]["actions"], "read");
    assert_eq!(base["permissions"]["contents"], "read");
    assert_eq!(base["outputs"]["sha"], "${{ steps.find.outputs.sha }}");
    assert_eq!(
        base["outputs"]["last_green"],
        "${{ steps.find.outputs.last_green }}"
    );
}

/// The alert names the range the base job found, which checked ancestry over
/// every event's passes, not the one it would find among its own event's runs.
#[test]
fn the_alert_reads_the_last_pass_the_base_job_found() {
    let workflow = workflow();
    let steps = workflow["jobs"]["email-e2e-alert"]["steps"]
        .as_sequence()
        .expect("steps");
    let decide = steps
        .iter()
        .find(|step| step["id"] == "decide")
        .expect("decide step");
    assert_eq!(
        decide["env"]["EMAIL_E2E_ALERT_LAST_GREEN"],
        "${{ needs.base.outputs.last_green }}"
    );
}

const UNAVAILABLE: &str = "unavailable";

/// Runs `scripts/main_tests_base.sh` with `gh` faked by `runs` (the shas of
/// passing runs, newest first) and `statuses` (the compare API's status for
/// each sha; a missing sha fails, like an unknown commit), on `main`. Returns
/// what it wrote to its outputs, but `main_caches`, and its log.
fn find_base(event: &str, runs: &[&str], statuses: &[(&str, &str)]) -> (String, String) {
    let (output, log) = run_base(event, runs, statuses, "refs/heads/main");
    let output = output
        .lines()
        .filter(|line| !line.starts_with("main_caches="))
        .map(|line| format!("{line}\n"))
        .collect();
    (output, log)
}

/// [`find_base`] on `git_ref`, with every output.
fn run_base(
    event: &str,
    runs: &[&str],
    statuses: &[(&str, &str)],
    git_ref: &str,
) -> (String, String) {
    let dir = tempfile::tempdir().expect("temp dir");
    let fake = dir.path().join("gh");
    let statuses: String = statuses
        .iter()
        .map(|(sha, status)| format!("{sha} {status}\n"))
        .collect();
    // `UNAVAILABLE` stands for a history the API does not return.
    if runs != [UNAVAILABLE] {
        std::fs::write(dir.path().join("runs"), runs.join("\n") + "\n").expect("runs");
    }
    std::fs::write(dir.path().join("statuses"), statuses).expect("statuses");
    std::fs::write(
        &fake,
        r#"#!/usr/bin/env bash
set -euo pipefail
case "$2" in
  */runs\?*) [ -f "$FAKE/runs" ] || exit 22; cat "$FAKE/runs" ;;
  */compare/*)
    sha=${2##*/compare/}; sha=${sha%%...*}
    line=$(grep "^$sha " "$FAKE/statuses") || exit 1
    echo "${line#* }"
    ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#,
    )
    .expect("fake gh");
    let chmod = Command::new("chmod")
        .arg("+x")
        .arg(&fake)
        .status()
        .expect("chmod");
    assert!(chmod.success());
    let output_file = dir.path().join("output");
    std::fs::write(&output_file, "").expect("output");
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        std::iter::once(dir.path().to_path_buf()).chain(std::env::split_paths(&inherited)),
    )
    .expect("PATH");
    let run = Command::new("bash")
        .arg("-c")
        .arg(include_str!("../scripts/main_tests_base.sh"))
        .env("PATH", path)
        .env("FAKE", dir.path())
        .env("EVENT", event)
        .env("GITHUB_OUTPUT", &output_file)
        .env("GITHUB_REPOSITORY", "owner/repo")
        .env("GITHUB_SHA", "head")
        .env("GITHUB_REF", git_ref)
        .env("WORKFLOW_FILE", FILE)
        .output()
        .expect("script runs");
    assert!(run.status.success(), "{run:?}");
    (
        std::fs::read_to_string(output_file).expect("output"),
        String::from_utf8_lossy(&run.stdout).into_owned(),
    )
}

#[test]
fn a_push_tests_the_changes_since_the_newest_pass_it_descends_from() {
    let (output, log) = find_base(
        "push",
        &["rewritten", "older", "oldest"],
        &[
            ("rewritten", "diverged"),
            ("older", "ahead"),
            ("oldest", "ahead"),
        ],
    );
    assert_eq!(output, "last_green=older\nsha=older\n", "{log}");
}

#[test]
fn a_push_of_the_commit_that_passed_compares_with_itself() {
    let (output, _) = find_base("push", &["head"], &[("head", "identical")]);
    assert_eq!(output, "last_green=head\nsha=head\n");
}

#[test]
fn an_unknown_commit_is_skipped() {
    let (output, _) = find_base("push", &["gone", "older"], &[("older", "ahead")]);
    assert_eq!(output, "last_green=older\nsha=older\n");
}

#[test]
fn with_no_pass_to_compare_with_every_suite_runs() {
    let (output, log) = find_base("push", &["other"], &[("other", "behind")]);
    assert_eq!(output, "last_green=\nsha=\n");
    assert!(log.contains("running every suite"), "{log}");
}

#[test]
fn the_sweep_and_a_run_by_hand_test_everything() {
    // They still name the last pass, for the alert and the main guard.
    for event in ["schedule", "workflow_dispatch"] {
        let (output, _) = find_base(event, &["older"], &[("older", "ahead")]);
        assert_eq!(output, "last_green=older\nsha=\n", "{event}");
    }
}

/// The history is context: without it every suite runs, for any event.
#[test]
fn without_the_history_every_suite_runs() {
    for event in ["push", "schedule", "workflow_dispatch"] {
        let (output, _) = find_base(event, &[UNAVAILABLE], &[]);
        assert_eq!(output, "last_green=\nsha=\n", "{event}");
    }
}

/// Only a run of `main` itself uses `main`'s caches: an expression's `==`
/// ignores case, so the base job compares the ref.
#[test]
fn only_main_itself_uses_mains_caches() {
    for (git_ref, main_caches) in [
        ("refs/heads/main", "true"),
        ("refs/heads/Main", "false"),
        ("refs/heads/MAIN", "false"),
        ("refs/heads/topic", "false"),
    ] {
        let (output, _) = run_base("workflow_dispatch", &[UNAVAILABLE], &[], git_ref);
        assert!(
            output.starts_with(&format!("main_caches={main_caches}\n")),
            "{git_ref}: {output}"
        );
    }
}

/// A turn from green to red starts the guard on the red commit, the last
/// green one and this run; nothing else can.
#[test]
fn a_turn_to_red_starts_the_guard() {
    let workflow = workflow();
    let jobs = &workflow["jobs"];
    let alert = &jobs["email-e2e-alert"];
    assert_eq!(
        alert["outputs"]["turned_red"],
        "${{ steps.decide.outputs.turned_red }}"
    );
    assert_eq!(
        alert["outputs"]["last_green"],
        "${{ steps.decide.outputs.last_green }}"
    );
    let guard = &jobs["guard"];
    assert_eq!(guard["needs"][0], "email-e2e-alert");
    assert_eq!(
        guard["if"],
        "!cancelled() && (needs.email-e2e-alert.outputs.turned_red == 'true' && needs.email-e2e-alert.outputs.last_green != '')"
    );
    assert_eq!(guard["permissions"]["actions"], "write");
    assert!(guard["permissions"]["contents"].is_null(), "{guard:?}");
    let step = &guard["steps"][0];
    assert_eq!(
        step["run"],
        r#"gh workflow run main_guard.yml --repo "$GITHUB_REPOSITORY" --ref main -f red_sha="$RED" -f green_sha="$GREEN" -f run_id="$RUN""#
    );
    assert_eq!(step["env"]["RED"], "${{ github.sha }}");
    assert_eq!(
        step["env"]["GREEN"],
        "${{ needs.email-e2e-alert.outputs.last_green }}"
    );
    assert_eq!(step["env"]["RUN"], "${{ github.run_id }}");
}
