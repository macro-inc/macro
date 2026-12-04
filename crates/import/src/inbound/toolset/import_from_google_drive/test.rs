use super::*;

#[test]
fn a_ready_plan_is_presented_with_its_counts() {
    let report = NotionImportReport {
        status: Some(RunStatus::Ready),
        skip: 4,
        drive: Some(DriveReport {
            folders: 3,
            documents: 12,
            files: 40,
            bytes: 5 * 1024 * 1024 + 1,
            ..DriveReport::default()
        }),
        ..NotionImportReport::default()
    };
    let text = message(NotionImportAction::Plan, &report);
    assert!(text.contains("\"source\":\"google_drive\""), "{text}");
    assert!(
        text.contains("3 folders, 12 documents and 40 files (6 MB to download); 4 skipped"),
        "{text}"
    );
    assert!(text.contains("Should I kick it off?"));
    assert!(!text.contains("sharing"));
}

#[test]
fn a_running_plan_is_presented_without_polling() {
    let report = NotionImportReport {
        status: Some(RunStatus::Running),
        ..NotionImportReport::default()
    };
    let text = message(NotionImportAction::Plan, &report);
    assert!(text.contains("Present the review now"));
    assert!(text.contains("Do not wait or poll"));
    assert!(
        text.contains("do not call DecideReview while it is still being planned"),
        "{text}"
    );
}

#[test]
fn the_tool_names_its_review_source_and_asks_only_when_ready() {
    let schema = serde_json::to_string(&schemars::schema_for!(ImportFromGoogleDrive)).unwrap();
    assert!(
        schema.contains("drafts [{source: google_drive}]"),
        "{schema}"
    );
    assert!(
        schema.contains("Once the plan is ready, ask Should I kick it off?"),
        "{schema}"
    );
}

#[test]
fn an_import_not_rolled_out_is_an_answer_that_hands_back_to_the_connector_import() {
    let answer = respond(
        NotionImportAction::Plan,
        false,
        Err(ImportError::NotRolledOut(ImportSource::GoogleDrive)),
    )
    .unwrap();

    assert!(!answer.available);
    assert!(
        answer
            .message
            .contains("nothing was read from Google Drive")
    );
    assert!(answer.message.contains("Do not retry"));
    assert!(answer.message.contains("connected Google Drive tools"));
    assert_eq!(answer.report.status, None);
}

#[test]
fn a_failure_stays_an_error() {
    let failed = respond(
        NotionImportAction::Plan,
        true,
        Err(ImportError::Drive(
            import_drive::domain::DriveError::NotConnected,
        )),
    );

    assert!(failed.is_err());
}

#[test]
fn with_the_flag_off_status_and_cancel_answer_for_the_run_but_say_unavailable() {
    let run = NotionImportReport {
        status: Some(RunStatus::Completed),
        imported: 7,
        ..NotionImportReport::default()
    };
    for action in [NotionImportAction::Status, NotionImportAction::Cancel] {
        let answer = respond(action, false, Ok(run.clone())).unwrap();
        assert!(!answer.available, "{action:?}");
        assert_eq!(answer.report.imported, 7, "{action:?}");
        assert!(
            answer.message.contains("do not plan or approve it again"),
            "{action:?}"
        );
    }
    let on = respond(NotionImportAction::Status, true, Ok(run)).unwrap();
    assert!(on.available);
    assert!(!on.message.contains("not available"));
}
