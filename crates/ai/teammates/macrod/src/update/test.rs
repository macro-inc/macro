use super::*;

#[test]
fn only_release_builds_update() {
    assert!(updates_enabled(Some("v2026.10.28.1"), true, None));
    assert!(!updates_enabled(None, true, None));
    assert!(!updates_enabled(
        Some("wolf/macrod-self-update"),
        true,
        None
    ));
}

#[test]
fn the_config_and_the_environment_each_turn_updates_off() {
    assert!(!updates_enabled(Some("v2026.10.28.1"), false, None));
    for value in ["1", "true", "yes"] {
        assert!(
            !updates_enabled(Some("v2026.10.28.1"), true, Some(value)),
            "{value}"
        );
    }
    for value in ["", "0", "false", "FALSE"] {
        assert!(
            updates_enabled(Some("v2026.10.28.1"), true, Some(value)),
            "{value:?}"
        );
    }
}

#[test]
fn unrecognized_manifest_tag_is_dropped_from_the_record() {
    let current = ReleaseVersion::parse("v2026.1.1.1").unwrap();
    let (logs, mut next) = OperationalLogs::capture();
    record_check(
        &logs,
        current,
        Some("branch/synthetic-private-tag"),
        CheckOutcome::UnrecognizedTag,
    );
    let record = next().unwrap();
    assert_eq!(record["outcome"], "unrecognized_tag");
    assert!(record["latest"].is_null());
    assert!(!record.to_string().contains("synthetic-private-tag"));
}

#[tokio::test]
async fn download_records_exclude_smoke_test_stdout_and_fetch_urls() {
    let sentinel = "synthetic-update-private";
    let error = reqwest::Client::new()
        .get(format!("http://localhost:0/{sentinel}"))
        .send()
        .await
        .unwrap_err();
    let errors = [
        (
            UpdateError::SmokeTest(format!("stdout: {sentinel}")),
            "smoke_test_failed",
        ),
        (
            UpdateError::Fetch(release::FetchError::Http(error)),
            "fetch_failed",
        ),
    ];
    let (logs, mut next) = OperationalLogs::capture();
    for (error, expected) in errors {
        logs.record(Record::UpdateDownload {
            version: ReleaseTag::parse("v2026.1.2.1").unwrap(),
            bytes: 1,
            checksum_ok: expected != "fetch_failed",
            result: download_result(&Err(error)),
        });
        let record = next().unwrap();
        assert_eq!(record["result"], expected);
        assert!(!record.to_string().contains(sentinel));
    }
}

#[test]
fn startup_records_are_typed_for_panel_and_service() {
    use crate::telemetry::operational::Mode;

    let (logs, mut next) = OperationalLogs::capture();
    log::startup(&OperationalLogs::default(), Mode::Panel, false, false, None);
    assert!(next().is_none());
    for (mode, expected) in [(Mode::Panel, "panel"), (Mode::Service, "service")] {
        log::startup(&logs, mode, false, false, None);
        let startup = next().unwrap();
        assert_eq!(startup["kind"], "startup");
        assert_eq!(startup["mode"], expected);
        assert_eq!(startup["from_handoff"], false);
    }
}

#[cfg(unix)]
#[test]
fn failed_swap_emits_an_apply_record_with_the_planned_method_and_prompt_count() {
    let fixture = tempfile::tempdir().unwrap();
    let (logs, mut next) = OperationalLogs::capture();
    let update = StagedUpdate {
        tag: "v2026.1.1.2".to_owned(),
        staged: fixture.path().join("synthetic-private-path"),
        installation: Installation::at(fixture.path().join("macrod")),
    };
    assert!(update.swap(&logs, 3).is_err());
    let record = next().unwrap();
    assert_eq!(record["method"], "execve_handoff");
    assert_eq!(record["active_prompts"], 3);
    assert_eq!(record["result"], "swap_failed");
    assert!(!record.to_string().contains("synthetic-private-path"));
}
