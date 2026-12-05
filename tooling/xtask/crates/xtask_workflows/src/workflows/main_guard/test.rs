use super::*;

fn yaml() -> String {
    main_guard().to_string().expect("workflow yaml")
}

fn workflow() -> serde_yaml::Value {
    serde_yaml::from_str(&yaml()).expect("workflow parses")
}

fn job_text(workflow: &serde_yaml::Value, id: &str) -> String {
    serde_yaml::to_string(&workflow["jobs"][id]).expect("job")
}

fn step<'a>(job: &'a serde_yaml::Value, name: &str) -> &'a serde_yaml::Value {
    job["steps"]
        .as_sequence()
        .expect("steps")
        .iter()
        .find(|step| step["name"] == name)
        .unwrap_or_else(|| panic!("no step {name}"))
}

/// Only a dispatch starts it, one run per red commit, never cancelled.
#[test]
fn runs_only_when_dispatched_once_per_red_commit() {
    let workflow = workflow();
    let on = &workflow["on"];
    assert!(
        on["push"].is_null() && on["pull_request"].is_null(),
        "{on:?}"
    );
    for input in [RED_INPUT, GREEN_INPUT, RUN_INPUT] {
        assert_eq!(on["workflow_dispatch"]["inputs"][input]["required"], true);
    }
    assert_eq!(
        workflow["concurrency"]["group"],
        "main-guard-${{ inputs.red_sha }}"
    );
    assert_eq!(workflow["concurrency"]["cancel-in-progress"], false);
    assert_eq!(workflow["permissions"]["contents"], "read");
}

/// The jobs that run the repository's tests hold no secret and no token that
/// can write, and mount no volume pull request jobs write.
#[test]
fn test_jobs_hold_no_secret_and_share_no_pull_request_cache() {
    let workflow = workflow();
    for id in ["find_web", "propose_web", "find_cloud", "propose_cloud"] {
        let job = &workflow["jobs"][id];
        assert_eq!(job["permissions"]["contents"], "read", "{id}");
        assert!(
            job["permissions"]
                .as_mapping()
                .expect("permissions")
                .values()
                .all(|level| level == "read"),
            "{id}"
        );
        let text = job_text(&workflow, id);
        assert!(!text.contains("${{ secrets."), "{id}: {text}");
        // Only the red run's reports are downloaded with the read-only token.
        assert_eq!(
            text.matches("${{ github.token }}").count(),
            usize::from(id.starts_with("find")),
            "{id}: {text}"
        );
        assert!(!text.contains("seed-cache"), "{id}: {text}");
        assert!(
            !text.contains(&crate::workflows::vars::node_modules_volume_dir()),
            "{id}: {text}"
        );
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
    // The agent's key reaches the agent jobs only, which run no test.
    let yaml = yaml();
    assert_eq!(
        yaml.matches("${{ secrets.MAIN_GUARD_AGENT_KEY }}").count(),
        2,
        "{yaml}"
    );
    for id in ["agent_web", "agent_cloud"] {
        let text = job_text(&workflow, id);
        assert!(text.contains("MAIN_GUARD_AGENT_KEY"), "{id}");
        assert!(
            !text.contains("setup-reqs-web") && !text.contains("postgres"),
            "{id}: {text}"
        );
        assert!(!text.contains("MAIN_GUARD_TOKEN"), "{id}");
    }
}

/// Each suite's jobs run only for a suite whose report names a failure,
/// read only its own reports, and pass their findings on by artifact.
#[test]
fn each_suite_is_bisected_from_its_own_reports() {
    let workflow = workflow();
    for (suite, reports) in [
        ("web", "main-tests-report-web-*"),
        ("cloud", "main-tests-report-cloud-storage"),
    ] {
        let find = &workflow["jobs"][format!("find_{suite}")];
        assert_eq!(
            find["if"],
            format!("needs.triage.outputs.{suite} == 'true'")
        );
        assert_eq!(
            find["outputs"]["culprit"],
            "${{ steps.find.outputs.culprit }}"
        );
        let download = step(find, "Download the red run's test reports");
        assert_eq!(download["with"]["pattern"], reports);
        assert_eq!(download["with"]["run-id"], "${{ inputs.run_id }}");
        let guard = step(find, "Find the culprit");
        assert_eq!(guard["env"]["MAIN_GUARD_SUITE"], suite);
        assert_eq!(guard["env"]["MAIN_GUARD_RED"], "${{ inputs.red_sha }}");
        assert_eq!(guard["env"]["MAIN_GUARD_GREEN"], "${{ inputs.green_sha }}");
        let upload = find["steps"]
            .as_sequence()
            .expect("steps")
            .last()
            .expect("upload");
        assert_eq!(upload["with"]["name"], format!("main-guard-found-{suite}"));
        assert_eq!(upload["with"]["overwrite"], "true");

        let agent = &workflow["jobs"][format!("agent_{suite}")];
        assert_eq!(
            agent["if"],
            format!("needs.find_{suite}.outputs.culprit != '' && vars.MAIN_GUARD_AGENT != ''")
        );

        let propose = &workflow["jobs"][format!("propose_{suite}")];
        // It runs whether the agent was skipped, failed or finished.
        assert_eq!(
            propose["if"],
            format!(
                "!cancelled() && needs.find_{suite}.result == 'success' && needs.find_{suite}.outputs.culprit != ''"
            )
        );
        assert_eq!(
            step(propose, &format!("Download main-guard-patch-{suite}"))["if"],
            format!("needs.agent_{suite}.result == 'success'")
        );
        let upload = propose["steps"]
            .as_sequence()
            .expect("steps")
            .last()
            .expect("upload");
        assert_eq!(upload["with"]["name"], format!("main-guard-{suite}"));
    }
    let cloud = job_text(&workflow, "find_cloud");
    assert!(
        cloud.contains("postgres") && cloud.contains("redis"),
        "{cloud}"
    );
    // No remote cache, so no Namespace token reaches the tests, and
    // code-mode assets built on the job's own volume.
    assert!(!cloud.contains("nsc cache sccache"), "{cloud}");
    assert!(cloud.contains("CODE_MODE_ASSETS_LOCAL: 'true'"), "{cloud}");
    // The profile Main Tests runs nextest with.
    assert!(cloud.contains("NEXTEST_PROFILE: ci"), "{cloud}");
    // Each probe starts on an empty Postgres and Redis.
    assert!(cloud.contains("DROP DATABASE"), "{cloud}");
    assert!(cloud.contains("FLUSHALL"), "{cloud}");
}

/// Triage checks the inputs against the red run before anything runs.
#[test]
fn triage_checks_the_inputs() {
    let workflow = workflow();
    // Only `main`'s copy of the workflow runs, and every other job waits on triage.
    assert_eq!(
        workflow["jobs"]["triage"]["if"],
        "github.ref == 'refs/heads/main'"
    );
    let read = step(
        &workflow["jobs"]["triage"],
        "Check the inputs and read the reports",
    );
    assert_eq!(read["env"]["MAIN_GUARD_RUN_ID"], "${{ inputs.run_id }}");
    assert_eq!(read["env"]["GH_TOKEN"], "${{ github.token }}");
    assert!(
        read["run"]
            .as_str()
            .expect("run")
            .contains("await triageStep();"),
        "{read:?}"
    );
}

/// Only the report job holds the token, runs no repository code, opens a
/// pull request and tells Macro Alerts whatever the guard jobs did.
#[test]
fn the_report_job_opens_the_pull_request() {
    let workflow = workflow();
    let report = &workflow["jobs"]["report"];
    assert_eq!(
        report["if"],
        "!cancelled() && github.ref == 'refs/heads/main'"
    );
    // Its token, and the agent's key, are secrets of an environment only
    // `main` can use.
    for id in ["report", "agent_web", "agent_cloud"] {
        assert_eq!(
            workflow["jobs"][id]["environment"]["name"], ENVIRONMENT,
            "{id}"
        );
    }
    // Main's whole history, to check the culprit and rebuild its revert.
    let checkout = &report["steps"][0]["with"];
    assert_eq!(checkout["fetch-depth"], "0");
    assert_eq!(checkout["filter"], "blob:none");
    let needs: Vec<&str> = report["needs"]
        .as_sequence()
        .expect("needs")
        .iter()
        .filter_map(|need| need.as_str())
        .collect();
    assert_eq!(
        needs,
        [
            "triage",
            "find_web",
            "agent_web",
            "propose_web",
            "find_cloud",
            "agent_cloud",
            "propose_cloud"
        ]
    );
    let text = serde_yaml::to_string(report).expect("report");
    assert!(
        text.contains("GH_TOKEN: ${{ secrets.MAIN_GUARD_TOKEN }}"),
        "{text}"
    );
    assert!(
        text.contains("RESULTS: find-web=${{ needs.find_web.result }} agent-web=${{ needs.agent_web.result }} propose-web=${{ needs.propose_web.result }} find-cloud="),
        "{text}"
    );
    assert!(
        !text.contains("--admin") && !text.contains("gh pr merge") && !text.contains("--force"),
        "{text}"
    );
    assert!(!text.contains("bun ") && !text.contains("cargo "), "{text}");
    let post = report["steps"]
        .as_sequence()
        .expect("steps")
        .last()
        .expect("post");
    assert_eq!(post["if"], "always()");
    assert_eq!(
        workflow.to_owned()["jobs"]
            .as_mapping()
            .expect("jobs")
            .iter()
            .filter(|(_, job)| serde_yaml::to_string(job)
                .expect("job")
                .contains("MAIN_GUARD_TOKEN"))
            .count(),
        1,
        "only the report job has the token"
    );
}

/// The tests run without any token: the engine removes them from the tests'
/// environment, whatever the step holds.
#[test]
fn the_tests_never_see_a_token() {
    let engine = include_str!("../scripts/main_guard.ts");
    assert!(
        engine.contains(
            "const { MAIN_GUARD_AGENT_KEY: _key, GH_TOKEN: _token, GITHUB_TOKEN: _github, ...env } = process.env;"
        ),
        "{engine}"
    );
}

/// The dry runs of `scripts/main_guard.test.ts` in throwaway repositories:
/// flake detection, the exact culprit, the protected paths, a clean revert
/// and its pull request, an abandoned conflicting revert, the agent's
/// limits, and the report job's checks.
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
