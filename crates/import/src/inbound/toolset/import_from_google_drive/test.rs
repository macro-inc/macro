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
