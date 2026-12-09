use super::*;

#[test]
fn bootstrap_defers_preview_until_activation_without_hiding_paused_services() {
    let mut config = serde_json::json!({"services": {
        "ready": {},
        "pending": {"bootstrap_pending": "Requires first-time setup"},
        "paused": {"deploy_enabled": false}
    }});
    let changed = [".github/services-config.json"];
    assert_eq!(
        detect(&changed, &config),
        serde_json::json!(["paused", "ready"])
    );
    config["services"]["pending"]
        .as_object_mut()
        .unwrap()
        .remove("bootstrap_pending");
    assert_eq!(
        detect(&changed, &config),
        serde_json::json!(["paused", "pending", "ready"])
    );
}

/// Run the detect script against `changed` and return the services it picks.
fn detect(changed: &[&str], config: &serde_json::Value) -> serde_json::Value {
    detect_from(changed, config, None, &[])
}

/// Run detection with the base config and rename sources available to the job.
fn detect_from(
    changed: &[&str],
    config: &serde_json::Value,
    base_config: Option<&serde_json::Value>,
    rename_sources: &[&str],
) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    let github = dir.path().join(".github");
    std::fs::create_dir(&github).unwrap();
    std::fs::write(
        dir.path().join("rename-sources.json"),
        serde_json::to_string(rename_sources).unwrap(),
    )
    .unwrap();
    std::fs::write(github.join("services-config.json"), config.to_string()).unwrap();
    if let Some(base) = base_config {
        std::fs::write(
            dir.path().join("base-services-config.json"),
            base.to_string(),
        )
        .unwrap();
    }
    let output_path = dir.path().join("output");
    std::fs::write(&output_path, "").unwrap();
    let output = std::process::Command::new("bash")
        .args([
            "-euo",
            "pipefail",
            "-c",
            &detect_affected_services().value.run.unwrap(),
        ])
        .current_dir(dir.path())
        .env("RUNNER_TEMP", dir.path())
        .env("CHANGED_FILES", serde_json::to_string(changed).unwrap())
        .env("GITHUB_OUTPUT", &output_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = std::fs::read_to_string(output_path).unwrap();
    let services = result
        .lines()
        .find_map(|line| line.strip_prefix("services="))
        .unwrap_or_else(|| panic!("no services output: {result}"));
    serde_json::from_str(services).unwrap()
}

#[test]
fn previews_only_stacks_whose_infra_changed() {
    let config: serde_json::Value = serde_json::from_str(include_str!(
        "../../../testdata/pulumi-preview-services.json"
    ))
    .unwrap();
    let all = serde_json::json!(["email-service", "kafka-cluster"]);
    let none = serde_json::json!([]);
    let cases: &[(&[&str], serde_json::Value)] = &[
        // Code, lockfile, and query-cache changes never reach a stack definition.
        (&["Cargo.lock"], none.clone()),
        (&["Cargo.toml", ".sqlx/query-abc.json"], none.clone()),
        (&["services/email_service/src/main.rs"], none.clone()),
        (
            &[
                include_str!("../../../testdata/pulumi-preview-email-source.txt"),
                "flake.lock",
            ],
            none.clone(),
        ),
        (
            &[include_str!(
                "../../../testdata/pulumi-preview-topic-source.txt"
            )],
            none.clone(),
        ),
        (&[".github/workspace-dep-closures.json"], none.clone()),
        (
            &["infra/stacks/email-service/index.ts"],
            serde_json::json!(["email-service"]),
        ),
        (
            &["infra/stacks/kafka-cluster/topics.ts", "Cargo.lock"],
            serde_json::json!(["kafka-cluster"]),
        ),
        (
            &[".github/kafka-cluster-topics.json"],
            serde_json::json!(["kafka-cluster"]),
        ),
        // Docs and the Nix setup actions change no stack.
        (&["infra/README.md"], none.clone()),
        (&["infra/stacks/email-service/README.md"], none.clone()),
        (&[".github/actions/setup-nix/action.yml"], none.clone()),
        (&[".github/actions/teardown-nix/action.yml"], none.clone()),
        // Unmapped stacks warn instead of previewing.
        (&["infra/stacks/github-runners/runner.ts"], none.clone()),
        (&["infra/local/compose.yml"], none.clone()),
        // Shared infra code and root manifests affect every stack.
        (&["infra/packages/resources/src/index.ts"], all.clone()),
        (&["infra/bun.lock"], all.clone()),
        (
            &[".github/workflows/reusable_preview_service.yml"],
            all.clone(),
        ),
        (
            &[".github/scripts/build-cloud-storage-lambdas-nix.sh"],
            all.clone(),
        ),
    ];
    for (changed, expected) in cases {
        assert_eq!(&detect(changed, &config), expected, "changed: {changed:?}");
    }
}

#[test]
fn previews_rename_destination_and_standalone_deletion() {
    let config = serde_json::json!({"services": {
        "source": {"stack_path": "infra/stacks/source/**"},
        "destination": {"stack_path": "infra/stacks/destination/**"},
        "deleted": {"stack_path": "infra/stacks/deleted/**"}
    }});
    let source = "infra/stacks/source/index.ts";
    let files = [
        source,
        "infra/stacks/destination/index.ts",
        "infra/stacks/deleted/index.ts",
    ];
    assert_eq!(
        detect_from(&files, &config, None, &[source]),
        serde_json::json!(["deleted", "destination"])
    );
}

/// A services config change previews the services whose entry changed; any
/// other change to the file, or a base that can't be read, previews them all.
#[test]
fn services_config_changes_preview_the_services_whose_entry_changed() {
    let base = serde_json::json!({
        "defaults": {"memory": 512},
        "services": {
            "email-service": {"stack_path": "infra/stacks/email-service/**", "cpu": 256},
            "kafka-cluster": {"stack_path": "infra/stacks/kafka-cluster/**"}
        }
    });
    let changed = [".github/services-config.json"];
    let mut one = base.clone();
    one["services"]["email-service"]["cpu"] = serde_json::json!(512);
    assert_eq!(
        detect_from(&changed, &one, Some(&base), &[]),
        serde_json::json!(["email-service"])
    );
    let mut added = base.clone();
    added["services"]["new-service"] = serde_json::json!({"cpu": 256});
    assert_eq!(
        detect_from(&changed, &added, Some(&base), &[]),
        serde_json::json!(["new-service"])
    );
    let mut shared = base.clone();
    shared["defaults"]["memory"] = serde_json::json!(1024);
    assert_eq!(
        detect_from(&changed, &shared, Some(&base), &[]),
        serde_json::json!(["email-service", "kafka-cluster"])
    );
    assert_eq!(
        detect_from(&changed, &one, None, &[]),
        serde_json::json!(["email-service", "kafka-cluster"])
    );
}

/// Only the label runs a preview: no push, and no other label.
#[test]
fn previews_run_only_when_requested() {
    let yaml = pulumi_preview_pr().to_string().expect("workflow yaml");
    let workflow: serde_yaml::Value = serde_yaml::from_str(&yaml).unwrap();
    let on = &workflow["on"]["pull_request"];
    assert_eq!(
        on["types"],
        serde_yaml::from_str::<serde_yaml::Value>("[labeled]").unwrap()
    );
    assert!(on.get("paths").is_none(), "{yaml}");
    let requested = format!(
        "github.event.label.name == '{RUN_LABEL}' && github.event.pull_request.head.repo.full_name == github.repository"
    );
    assert_eq!(
        workflow["jobs"]["detect-changes"]["if"].as_str(),
        Some(requested.as_str())
    );
    assert!(
        workflow["jobs"]["preview-status"]["if"]
            .as_str()
            .unwrap()
            .contains(&requested)
    );
    let group = workflow["concurrency"]["group"].as_str().unwrap();
    assert!(
        group.contains(&format!(
            "{requested} && github.run_attempt == '1' && 'requested' || github.run_id"
        )),
        "{group}"
    );
    assert_eq!(
        workflow["jobs"]["preview-services"]["strategy"]["max-parallel"],
        serde_yaml::Value::from(MAX_PARALLEL)
    );
    for job in ["detect-changes", "preview-status"] {
        assert!(
            workflow["jobs"][job]["timeout-minutes"].as_u64().is_some(),
            "{job}"
        );
    }
}

/// A config jq cannot parse fails the job instead of previewing nothing.
#[test]
fn an_unreadable_services_config_fails_detection() {
    let dir = tempfile::tempdir().unwrap();
    let github = dir.path().join(".github");
    std::fs::create_dir(&github).unwrap();
    std::fs::write(dir.path().join("rename-sources.json"), "[]").unwrap();
    std::fs::write(github.join("services-config.json"), r#"{"services": {"#).unwrap();
    let output_path = dir.path().join("output");
    std::fs::write(&output_path, "").unwrap();
    let output = std::process::Command::new("bash")
        .args([
            "-euo",
            "pipefail",
            "-c",
            &detect_affected_services().value.run.unwrap(),
        ])
        .current_dir(dir.path())
        .env("RUNNER_TEMP", dir.path())
        .env(
            "CHANGED_FILES",
            r#"["infra/stacks/email-service/index.ts"]"#,
        )
        .env("GITHUB_OUTPUT", &output_path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(std::fs::read_to_string(output_path).unwrap(), "");
}

/// A re-run leaves the label alone: its first attempt took the request, and a
/// label on the PR now asks for a newer preview.
#[test]
fn only_the_first_attempt_takes_the_label() {
    let step = serde_json::to_value(take_the_request()).unwrap();
    assert_eq!(step["if"], "github.run_attempt == '1'");
}

/// Runs the status job's summary with the given needs results.
fn status(detect: &str, has_changes: &str, previews: &str) -> (bool, String) {
    let output = std::process::Command::new("bash")
        .args(["-euo", "pipefail", "-c", &summary().value.run.unwrap()])
        .env("DETECT_RESULT", detect)
        .env("HAS_CHANGES", has_changes)
        .env("PREVIEW_SERVICES_RESULT", previews)
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

/// A failed detection fails the status instead of reporting no changes.
#[test]
fn status_fails_when_detection_failed() {
    let (passed, log) = status("failure", "", "skipped");
    assert!(!passed, "{log}");
    assert!(
        log.contains("Detecting the changed services failed"),
        "{log}"
    );
    assert!(status("success", "false", "skipped").0);
    assert!(status("success", "true", "success").0);
    assert!(!status("success", "true", "failure").0);
}
