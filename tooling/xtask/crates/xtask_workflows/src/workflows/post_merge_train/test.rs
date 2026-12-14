use std::io::Write;
use std::process::{Command, Stdio};

use super::*;
use crate::workflows::{deploy_on_push, main_tests, train_bisect};

fn parse(workflow: Workflow) -> serde_yaml::Value {
    let yaml = workflow.to_string().expect("workflow renders");
    serde_yaml::from_str(&yaml).expect("workflow parses")
}

#[test]
fn embedded_scripts_contain_no_actions_expressions() {
    for (name, source) in [
        ("post_merge_lanes.ts", LANES_TS),
        ("post_merge_coordinator.ts", COORDINATOR_TS),
        ("post_merge_report.ts", REPORT_TS),
        (
            "train_bisect.sh",
            include_str!("../scripts/train_bisect.sh"),
        ),
    ] {
        assert!(
            !source.contains("${{"),
            "{name} must not contain GitHub Actions expressions (${{{{)"
        );
    }
}

#[test]
fn post_merge_train_ts_unit_tests_pass() {
    let output = Command::new("node")
        .args(["--test", "post_merge_train.test.ts"])
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/workflows/scripts"
        ))
        .env_remove("BASH_ENV")
        .output()
        .expect("run post_merge_train.test.ts with Node");

    assert!(
        output.status.success(),
        "post_merge_train.test.ts failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Extract every `<<'NODE_SCRIPT' ... NODE_SCRIPT` block from a workflow and
/// execute its module-level parse/type-strip in Node (with `await main();`
/// removed) so broken bundling or duplicate imports fail `cargo test`.
#[test]
fn all_embedded_node_scripts_parse_and_load_in_node() {
    let workflows = [
        (COORDINATOR_FILE, train_coordinator()),
        (STATIC_FILE, train_static()),
        (WEB_FILE, train_web()),
        (RUST_FILE, train_rust()),
        (E2E_FILE, train_e2e()),
        (train_bisect::FILE, train_bisect::train_bisect()),
    ];

    let mut checked = 0usize;
    for (file, workflow) in workflows {
        let yaml = workflow.to_string().expect("workflow renders");
        let root: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("workflow parses");
        for (job_id, job) in root["jobs"].as_mapping().expect("jobs") {
            let Some(id) = job_id.as_str() else {
                continue;
            };
            if !matches!(id, "reconcile" | "report" | "broadcast") {
                continue;
            }
            for step in job["steps"].as_sequence().into_iter().flatten() {
                let Some(run) = step["run"].as_str() else {
                    continue;
                };
                let Some((_, rest)) = run.split_once("<<'NODE_SCRIPT'\n") else {
                    continue;
                };
                let (script, _) = rest
                    .rsplit_once("\nNODE_SCRIPT")
                    .unwrap_or_else(|| panic!("{file}/{job_id:?} missing closing NODE_SCRIPT"));
                let loadable = script
                    .trim_end()
                    .strip_suffix("await main();")
                    .unwrap_or_else(|| panic!("{file}/{job_id:?} expected trailing await main();"));

                let mut child = Command::new("node")
                    .args([
                        "--disable-warning=ExperimentalWarning",
                        "--input-type=module-typescript",
                    ])
                    .env_remove("BASH_ENV")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .expect("spawn node");
                child
                    .stdin
                    .take()
                    .expect("stdin")
                    .write_all(loadable.as_bytes())
                    .expect("write script");
                let out = child.wait_with_output().expect("wait node");
                assert!(
                    out.status.success(),
                    "{file}/{job_id:?} embedded TS failed to load in Node:\n{}",
                    String::from_utf8_lossy(&out.stderr)
                );
                checked += 1;
            }
        }
    }
    assert_eq!(
        checked, 6,
        "expected 6 embedded Node scripts across train workflows"
    );
}

#[test]
fn coordinator_watches_every_lane_matching_ts_manifest() {
    let coord = parse(train_coordinator());
    let watched: Vec<&str> = coord["on"]["workflow_run"]["workflows"]
        .as_sequence()
        .expect("workflow_run.workflows")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert_eq!(watched, [STATIC_NAME, WEB_NAME, RUST_NAME, E2E_NAME]);

    for (file, display) in [
        (STATIC_FILE, STATIC_NAME),
        (WEB_FILE, WEB_NAME),
        (RUST_FILE, RUST_NAME),
        (E2E_FILE, E2E_NAME),
    ] {
        assert!(
            LANES_TS.contains(&format!("workflow: '{file}'")),
            "post_merge_lanes.ts missing {file}"
        );
        assert!(
            LANES_TS.contains(&format!("displayName: '{display}'")),
            "post_merge_lanes.ts missing {display}"
        );
    }

    assert_eq!(coord["concurrency"]["group"], "train-coordinator");
    assert_eq!(coord["concurrency"]["cancel-in-progress"], false);
    assert!(
        coord["jobs"]["reconcile"]["if"]
            .as_str()
            .expect("reconcile if")
            .contains("vars.POST_MERGE_TRAIN == 'shadow' || vars.POST_MERGE_TRAIN == 'active'")
    );
}

#[test]
fn lanes_have_independent_concurrency_and_always_reporting() {
    for (lane, wf, expect_download) in [
        ("static", train_static(), false),
        ("web", train_web(), true),
        ("rust", train_rust(), true),
        ("e2e", train_e2e(), true),
    ] {
        let root = parse(wf);
        assert_eq!(root["permissions"]["contents"], "read", "{lane}");
        assert_eq!(root["concurrency"]["cancel-in-progress"], false, "{lane}");
        let group = root["concurrency"]["group"].as_str().expect("group");
        assert!(
            group.contains(&format!("train-{lane}-")) && group.contains("inputs.mode"),
            "{lane}: unexpected concurrency group {group}"
        );
        let report = &root["jobs"]["report"];
        let cond = report["if"].as_str().expect("report if");
        assert!(
            cond.contains("always()") && cond.contains("!cancelled()"),
            "{lane}: report must run on failures and timeouts: {cond}"
        );
        assert_eq!(report["permissions"]["statuses"], "write", "{lane}");
        assert_eq!(report["permissions"]["contents"], "write", "{lane}");
        let steps = report["steps"].as_sequence().expect("report steps");
        let downloads = steps
            .iter()
            .any(|s| s["name"].as_str() == Some("Download test reports"));
        assert_eq!(downloads, expect_download, "{lane}");
    }
}

#[test]
fn main_tests_skips_completely_when_post_merge_train_is_enabled() {
    let root = parse(main_tests::main_tests());
    let base_if = root["jobs"]["base"]["if"].as_str().expect("base if");
    let alert_if = root["jobs"]["email-e2e-alert"]["if"]
        .as_str()
        .expect("alert if");
    for cond in [base_if, alert_if] {
        assert!(
            cond.contains("vars.POST_MERGE_TRAIN == 'shadow' || vars.POST_MERGE_TRAIN == 'active'"),
            "main_tests job must gate off when train is enabled: {cond}"
        );
    }
}

#[test]
fn deploy_on_push_switches_cleanly_between_main_and_last_green() {
    let root = parse(deploy_on_push::deploy_on_push());
    let branches: Vec<&str> = root["on"]["push"]["branches"]
        .as_sequence()
        .expect("branches")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert_eq!(branches, ["main", vars::LAST_GREEN_BRANCH]);
    assert_eq!(
        root["concurrency"]["group"],
        "${{ github.workflow }}-${{ github.ref }}"
    );
    assert_eq!(root["concurrency"]["cancel-in-progress"], false);
    for root_job in ["deploy-cloud-storage", "build-web-app"] {
        let cond = root["jobs"][root_job]["if"].as_str().expect("root job if");
        assert!(
            cond.contains("refs/heads/last-green")
                && cond.contains("vars.POST_MERGE_TRAIN == 'active'"),
            "{root_job}: unexpected ref gate {cond}"
        );
    }
}

#[test]
fn bisect_workflow_uses_warm_caches_and_broadcasts_without_checkout() {
    let root = parse(train_bisect::train_bisect());
    let rust = &root["jobs"]["bisect-rust"];
    assert!(rust["services"]["postgres"].is_mapping());
    assert!(rust["services"]["redis"].is_mapping());

    let web = &root["jobs"]["bisect-web-static"];
    let web_steps = web["steps"].as_sequence().expect("web steps");
    assert!(web_steps.iter().any(|s| {
        s["name"].as_str() == Some("Setup Prereqs")
            && s["with"]["playwright"]
                .as_str()
                .is_some_and(|v| v.contains("inputs.lane == 'e2e'"))
    }));

    let broadcast = &root["jobs"]["broadcast"];
    assert_eq!(broadcast["permissions"]["contents"], "write");
    assert!(
        broadcast["steps"]
            .as_sequence()
            .expect("broadcast steps")
            .iter()
            .all(|s| s["uses"].is_null()),
        "broadcast job must not check out code"
    );
}

#[test]
fn train_static_passes_precomputed_tauri_vendoring_flag() {
    let static_wf = parse(train_static());
    let run_vendoring = static_wf["jobs"]["tauri-lockfiles"]["with"]["run_vendoring"]
        .as_str()
        .expect("train_static passes run_vendoring to tauri-lockfiles");
    assert!(
        run_vendoring.contains("needs.static-filter.outputs.tauri_vendoring"),
        "unexpected run_vendoring expression: {run_vendoring}"
    );
    assert!(
        static_wf["jobs"]["static-filter"]["outputs"]["tauri_vendoring"]
            .as_str()
            .is_some(),
        "static-filter must export tauri_vendoring"
    );

    let callee = parse(check_tauri_lockfiles::check_tauri_lockfiles());
    let steps = callee["jobs"]["check-tauri-lockfiles"]["steps"]
        .as_sequence()
        .expect("steps");
    let filter_step = steps
        .iter()
        .find(|s| s["id"].as_str() == Some("filter"))
        .expect("filter step");
    assert_eq!(
        filter_step["if"].as_str(),
        Some("inputs.run_vendoring == ''"),
        "paths-filter must skip when caller precomputes run_vendoring"
    );
}
