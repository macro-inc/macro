use super::*;

#[test]
fn bootstrap_excludes_all_deployment_matrices_until_activation() {
    let dir = tempfile::tempdir().unwrap();
    let github = dir.path().join(".github");
    std::fs::create_dir(&github).unwrap();
    let mut config = serde_json::json!({"services": {
        "ready": {"deploy_binaries": ["ready"], "deploy_lambdas": ["ready_lambda"]},
        "pending": {"bootstrap_pending": "Requires first-time setup", "deploy_binaries": ["pending"], "deploy_lambdas": ["pending_lambda"]},
        "paused": {"deploy_enabled": false, "deploy_binaries": ["paused"]}
    }});
    for expected in [
        serde_json::json!(["ready"]),
        serde_json::json!(["pending", "ready"]),
    ] {
        std::fs::write(github.join("services-config.json"), config.to_string()).unwrap();
        let output_path = dir.path().join("output");
        std::fs::write(&output_path, "").unwrap();
        let output = std::process::Command::new("bash")
            .args(["-euo", "pipefail", "-c", &set_matrix().value.run.unwrap()])
            .current_dir(dir.path())
            .env("GITHUB_OUTPUT", &output_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result = std::fs::read_to_string(output_path).unwrap();
        for matrix in ["matrix", "binaries", "lambdas"] {
            let prefix = format!("{matrix}=");
            let value = result
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap();
            let mut actual: Vec<String> = serde_json::from_str(value).unwrap();
            actual.sort();
            assert_eq!(serde_json::json!(actual), expected, "{result}");
        }
        config["services"]["pending"]
            .as_object_mut()
            .unwrap()
            .remove("bootstrap_pending");
    }
}

#[test]
fn email_and_document_storage_deploy_in_the_shared_matrix() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".github")).unwrap();
    std::fs::write(
        dir.path().join(".github/services-config.json"),
        serde_json::json!({"services": {
            "email-service": {},
            "document-storage-service": {},
            "unrelated": {}
        }})
        .to_string(),
    )
    .unwrap();
    let output_path = dir.path().join("output");
    std::fs::write(&output_path, "").unwrap();
    let output = std::process::Command::new("bash")
        .args(["-euo", "pipefail", "-c", &set_matrix().value.run.unwrap()])
        .current_dir(dir.path())
        .env("GITHUB_OUTPUT", &output_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = std::fs::read_to_string(output_path).unwrap();
    let matrix = result
        .lines()
        .find_map(|line| line.strip_prefix("matrix="))
        .unwrap();
    let mut services: Vec<String> = serde_json::from_str(matrix).unwrap();
    services.sort();
    assert_eq!(
        services,
        ["document-storage-service", "email-service", "unrelated"],
        "{result}"
    );

    let workflow = serde_json::to_value(deploy_all_services()).unwrap();
    let jobs = workflow["jobs"].as_object().unwrap();
    let deploy_jobs: Vec<&String> = jobs
        .keys()
        .filter(|job| job.starts_with("deploy-"))
        .collect();
    assert_eq!(deploy_jobs, ["deploy-early-services", "deploy-services"]);
    assert_eq!(
        jobs["deploy-services"]["strategy"]["matrix"]["service"],
        "${{ fromJSON(needs.setup.outputs.later) }}"
    );
    assert!(
        jobs["deploy-services"]["needs"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("migrate-db"))
    );
    let condition = jobs["deploy-services"]["if"].as_str().unwrap();
    for clause in [
        "needs.migrate-db.result == 'success'",
        "needs.apply-platform-stacks.result == 'success'",
        "!cancelled()",
        "!contains(needs.*.result, 'failure')",
        "!contains(needs.*.result, 'cancelled')",
    ] {
        assert!(condition.contains(clause), "{condition}");
    }
}

#[test]
fn summary_script_covers_failed_cancelled_and_noop_deployments() {
    let result = std::process::Command::new("bun")
        .args([
            "test",
            "./.github/scripts/check-service-deployment-results.test.ts",
        ])
        .current_dir(xtask_paths::repo_root())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn summary_uses_the_verified_immutable_bun_action() {
    let summary = serde_json::to_value(deployment_summary()).unwrap();
    let bun = summary["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["name"] == "Setup Bun")
        .unwrap();
    assert_eq!(
        bun["uses"],
        "oven-sh/setup-bun@0c5077e51419868618aeaa5fe8019c62421857d6"
    );
}

#[test]
fn the_watchdog_starts_with_the_migration_and_watches_its_job() {
    let workflow = serde_json::to_value(deploy_all_services()).unwrap();
    let jobs = workflow["jobs"].as_object().unwrap();
    let migrate = &jobs[MIGRATE_DB.id()];
    let watchdog = &jobs[MIGRATION_RUNNER_WATCHDOG.id()];

    assert_eq!(watchdog["needs"], migrate["needs"]);
    assert_eq!(watchdog["if"], migrate["if"]);
    assert_eq!(migrate["name"], MIGRATE_DB_NAME);
    assert_eq!(watchdog["name"], MIGRATION_RUNNER_WATCHDOG_NAME);
    assert_eq!(
        watchdog["runs-on"],
        runners::Runner::TinyNoCache
            .with_environment_priority(input("environment"))
            .to_string()
    );
    // It cancels the run, and needs nothing else.
    assert_eq!(
        watchdog["permissions"],
        serde_json::json!({"actions": "write"})
    );

    let env = &watchdog["steps"][0]["env"];
    assert_eq!(env["MIGRATION_JOB"], migrate["name"]);
    assert_eq!(env["MIGRATION_RUNNER_LABEL"], migrate["runs-on"]);
    assert_eq!(env["WATCHDOG_JOB"], watchdog["name"]);
    assert_eq!(
        env["WAIT_MINUTES"],
        MIGRATION_RUNNER_WAIT_MINUTES.to_string()
    );
    assert_eq!(
        env["DRAIN_MINUTES"],
        MIGRATION_RUNNER_DRAIN_MINUTES.to_string()
    );
}

#[test]
fn the_watchdog_cancels_only_a_migration_no_runner_takes() {
    let output = std::process::Command::new("node")
        .args(["--test", "migration_runner_watchdog.test.ts"])
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/workflows/scripts"
        ))
        .env_remove("BASH_ENV")
        .output()
        .expect("run the migration runner watchdog scenarios with Node");
    assert!(
        output.status.success(),
        "migration runner watchdog scenarios failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Runs the matrix step on `services` and returns its outputs by name.
fn matrices(services: serde_json::Value) -> Result<BTreeMap<String, Vec<String>>, String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".github")).unwrap();
    std::fs::write(
        dir.path().join(".github/services-config.json"),
        serde_json::json!({ "services": services }).to_string(),
    )
    .unwrap();
    let output_path = dir.path().join("output");
    std::fs::write(&output_path, "").unwrap();
    let output = std::process::Command::new("bash")
        .args(["-euo", "pipefail", "-c", &set_matrix().value.run.unwrap()])
        .current_dir(dir.path())
        .env("GITHUB_OUTPUT", &output_path)
        .output()
        .unwrap();
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Ok(std::fs::read_to_string(output_path)
        .unwrap()
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| {
            let mut services: Vec<String> = serde_json::from_str(value).unwrap();
            services.sort();
            (name.to_owned(), services)
        })
        .collect())
}

use std::collections::BTreeMap;

#[test]
fn a_service_others_deploy_after_deploys_in_the_stage_before_them() {
    let outputs = matrices(serde_json::json!({
        "harness": {"deploy_after": ["sandbox"]},
        "sandbox": {},
        "unrelated": {}
    }))
    .unwrap();
    assert_eq!(outputs["early"], ["sandbox"]);
    assert_eq!(outputs["later"], ["harness", "unrelated"]);
    assert_eq!(outputs["matrix"], ["harness", "sandbox", "unrelated"]);

    let workflow = serde_json::to_value(deploy_all_services()).unwrap();
    let jobs = workflow["jobs"].as_object().unwrap();
    assert_eq!(
        jobs["deploy-early-services"]["strategy"]["matrix"]["service"],
        "${{ fromJSON(needs.setup.outputs.early) }}"
    );
    let later_needs = jobs["deploy-services"]["needs"].as_array().unwrap();
    for job in [
        "deploy-early-services",
        "apply-platform-stacks",
        "migrate-db",
    ] {
        assert!(
            later_needs.contains(&serde_json::json!(job)),
            "{later_needs:?}"
        );
    }
    // A failed early stage fails the condition of the later one.
    let condition = jobs["deploy-services"]["if"].as_str().unwrap();
    assert!(
        condition.contains("!contains(needs.*.result, 'failure')"),
        "{condition}"
    );
    let early_needs = jobs["deploy-early-services"]["needs"].as_array().unwrap();
    assert!(early_needs.contains(&serde_json::json!("apply-platform-stacks")));
}

#[test]
fn deploying_after_a_service_that_is_not_deployed_is_refused() {
    let refused = matrices(serde_json::json!({
        "harness": {"deploy_after": ["sandbox"]},
        "sandbox": {"deploy_enabled": false}
    }))
    .unwrap_err();
    assert!(
        refused.contains("harness deploys after sandbox"),
        "{refused}"
    );
    let nested = matrices(serde_json::json!({
        "harness": {"deploy_after": ["sandbox"]},
        "sandbox": {"deploy_after": ["base"]},
        "base": {}
    }))
    .unwrap_err();
    assert!(nested.contains("sandbox deploys first"), "{nested}");
}

#[test]
fn the_repository_deploys_the_code_execution_service_before_the_harness() {
    let config: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(xtask_paths::repo_root().join(".github/services-config.json"))
            .unwrap(),
    )
    .unwrap();
    let outputs = matrices(config["services"].clone()).unwrap();
    assert_eq!(outputs["early"], ["code-execution-service"]);
    assert!(outputs["later"].contains(&"agent-harness-service".to_owned()));
}

#[test]
fn pulumi_scripts_download_provider_plugins_with_the_workflow_token() {
    let yaml = deploy_all_services().to_string().expect("workflow YAML");
    let root: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("parse");
    let mut checked = 0;
    for (job, body) in root["jobs"].as_mapping().expect("jobs") {
        for step in body["steps"].as_sequence().into_iter().flatten() {
            let runs_pulumi = step["run"]
                .as_str()
                .is_some_and(|run| run.contains("pulumi \"$@\"") || run.contains("pulumi up"));
            if !runs_pulumi {
                continue;
            }
            checked += 1;
            assert_eq!(
                step["env"]["GITHUB_TOKEN"].as_str(),
                Some("${{ github.token }}"),
                "{job:?}'s pulumi step downloads plugins from GitHub releases unauthenticated"
            );
        }
    }
    assert!(checked > 0, "the workflow runs pulumi");
}
