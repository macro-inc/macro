use super::*;

fn yaml() -> String {
    main_guard().to_string().expect("workflow yaml")
}

fn workflow() -> serde_yaml::Value {
    serde_yaml::from_str(&yaml()).expect("workflow parses")
}

/// Only a dispatch starts it, one run at a time, never cancelled.
#[test]
fn runs_only_when_dispatched_one_at_a_time() {
    let workflow = workflow();
    let on = &workflow["on"];
    assert!(
        on["push"].is_null() && on["pull_request"].is_null(),
        "{on:?}"
    );
    for input in [RED_INPUT, GREEN_INPUT, RUN_INPUT] {
        assert_eq!(on["workflow_dispatch"]["inputs"][input]["required"], true);
    }
    assert_eq!(workflow["concurrency"]["cancel-in-progress"], false);
    assert_eq!(workflow["permissions"]["contents"], "read");
}

/// The jobs that run the repository's code hold no token that can write, and
/// mount no volume pull request jobs write.
#[test]
fn guard_jobs_cannot_write_and_share_no_pull_request_cache() {
    let workflow = workflow();
    for id in ["triage", "web", "cloud"] {
        let job = &workflow["jobs"][id];
        assert_eq!(job["permissions"]["contents"], "read", "{id}");
        assert_eq!(job["permissions"]["actions"], "read", "{id}");
        let text = serde_yaml::to_string(job).expect("job");
        assert!(!text.contains("MAIN_GUARD_TOKEN"), "{id}: {text}");
        assert!(!text.contains("seed-cache"), "{id}: {text}");
        assert!(
            !text.contains(&crate::workflows::vars::node_modules_volume_dir()),
            "{id}: {text}"
        );
        if id != "triage" {
            assert!(
                job["runs-on"]
                    .as_str()
                    .expect("runs-on")
                    .contains(CACHE_TAG),
                "{id} has a volume of its own: {:?}",
                job["runs-on"]
            );
            let checkout = &job["steps"][0]["with"];
            assert_eq!(checkout["fetch-depth"], "0", "{id}");
            assert_eq!(checkout["persist-credentials"], "false", "{id}");
        }
    }
}

/// Each guard job runs only for a suite whose report names a failure, reads
/// only its own reports, and keeps what it found even when it fails.
#[test]
fn each_suite_is_bisected_from_its_own_reports() {
    let workflow = workflow();
    for (id, reports, flag) in [
        ("web", "main-tests-report-web-*", "web"),
        ("cloud", "main-tests-report-cloud-storage", "cloud"),
    ] {
        let job = &workflow["jobs"][id];
        assert_eq!(job["if"], format!("needs.triage.outputs.{flag} == 'true'"));
        let steps = job["steps"].as_sequence().expect("steps");
        let download = steps
            .iter()
            .find(|step| step["name"] == "Download the red run's test reports")
            .expect("download");
        assert_eq!(download["with"]["pattern"], reports);
        assert_eq!(download["with"]["run-id"], "${{ inputs.run_id }}");
        let guard = steps
            .iter()
            .find(|step| step["name"] == "Find the culprit")
            .expect("guard step");
        assert_eq!(guard["env"]["MAIN_GUARD_SUITE"], id);
        assert_eq!(guard["env"]["MAIN_GUARD_RED"], "${{ inputs.red_sha }}");
        assert_eq!(guard["env"]["MAIN_GUARD_GREEN"], "${{ inputs.green_sha }}");
        let upload = steps.last().expect("upload");
        assert_eq!(upload["with"]["name"], format!("main-guard-{id}"));
        assert_eq!(upload["if"], "always()");
    }
    let cloud = serde_yaml::to_string(&workflow["jobs"]["cloud"]).expect("cloud");
    assert!(
        cloud.contains("postgres") && cloud.contains("redis"),
        "{cloud}"
    );
}

/// Only the report job holds the token, runs no repository code, opens a
/// pull request and tells Macro Alerts whatever the guard jobs did.
#[test]
fn the_report_job_opens_the_pull_request() {
    let workflow = workflow();
    let report = &workflow["jobs"]["report"];
    assert_eq!(report["if"], "always()");
    let needs: Vec<&str> = report["needs"]
        .as_sequence()
        .expect("needs")
        .iter()
        .filter_map(|need| need.as_str())
        .collect();
    assert_eq!(needs, ["triage", "web", "cloud"]);
    let text = serde_yaml::to_string(report).expect("report");
    assert!(
        text.contains("GH_TOKEN: ${{ secrets.MAIN_GUARD_TOKEN }}"),
        "{text}"
    );
    assert!(
        text.contains("RESULTS: web=${{ needs.web.result }} cloud=${{ needs.cloud.result }}"),
        "{text}"
    );
    assert!(
        !text.contains("--admin") && !text.contains("gh pr merge"),
        "{text}"
    );
    assert!(!text.contains("bun ") && !text.contains("cargo "), "{text}");
    let post = report["steps"]
        .as_sequence()
        .expect("steps")
        .last()
        .expect("post");
    assert_eq!(post["if"], "always()");
}

/// The tests run without the agent's key: only the guard step has it, and
/// the engine removes it from the tests' environment.
#[test]
fn the_tests_never_see_the_agent_key() {
    let yaml = yaml();
    assert_eq!(
        yaml.matches("${{ secrets.MAIN_GUARD_AGENT_KEY }}").count(),
        2,
        "web and cloud guard steps only: {yaml}"
    );
    let engine = include_str!("../scripts/main_guard.ts");
    assert!(
        engine.contains(
            "const { MAIN_GUARD_AGENT_KEY: _key, GH_TOKEN: _token, ...env } = process.env;"
        ),
        "{engine}"
    );
}

/// The dry runs of `scripts/main_guard.test.ts` in throwaway repositories:
/// flake detection, the exact culprit, the migration guard, a clean revert and
/// its pull request, an abandoned conflicting revert, and the agent's limits.
#[test]
fn the_guard_dry_runs_pass() {
    let output = std::process::Command::new("node")
        .args(["--test", "main_guard.test.ts"])
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/workflows/scripts"
        ))
        .env_remove("BASH_ENV")
        .output()
        .expect("run the main guard dry runs with Node");
    assert!(
        output.status.success(),
        "main guard dry runs failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
