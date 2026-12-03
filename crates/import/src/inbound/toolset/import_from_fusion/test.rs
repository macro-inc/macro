use super::*;
use crate::domain::models::RunErrorKind;

#[test]
fn a_ready_plan_is_presented_with_its_folders_files_and_skips() {
    let report = NotionImportReport {
        status: Some(RunStatus::Ready),
        projects: 4,
        pages: 9,
        documents: 7,
        skip: 3,
        on_team: true,
        ..NotionImportReport::default()
    };
    let text = message(NotionImportAction::Plan, &report);
    assert!(text.contains("\"source\":\"fusion\""), "{text}");
    assert!(
        text.contains("4 folders and 9 files: 7 files to copy; 3 files and folders left in Fusion"),
        "{text}"
    );
    assert!(text.contains("Should I kick it off?"), "{text}");
}

#[test]
fn a_user_without_a_team_is_not_offered_team_sharing() {
    let report = NotionImportReport {
        status: Some(RunStatus::Running),
        ..NotionImportReport::default()
    };
    let text = message(NotionImportAction::Plan, &report);
    assert!(text.contains("do not offer team sharing"), "{text}");
    assert!(text.contains("Do not wait or poll status"), "{text}");
}

#[test]
fn a_finished_write_counts_every_failure() {
    let report = NotionImportReport {
        status: Some(RunStatus::Completed),
        imported: 10,
        failure_count: 2,
        ..NotionImportReport::default()
    };
    let text = message(NotionImportAction::Status, &report);
    assert!(
        text.contains("10 folders and files copied; 2 failed"),
        "{text}"
    );
}

#[test]
fn a_failed_plan_is_explained_from_its_kind_once() {
    let report = NotionImportReport {
        status: Some(RunStatus::Failed),
        error_kind: Some(RunErrorKind::AccessLost),
        ..NotionImportReport::default()
    };
    let text = message(NotionImportAction::Plan, &report);
    assert!(text.contains("reconnect Autodesk Fusion"), "{text}");
    assert!(text.contains("Do not plan again"), "{text}");
}

#[test]
fn the_tool_asks_to_start_only_a_ready_plan() {
    let schema = serde_json::to_string(&schemars::schema_for!(ImportFromFusion)).unwrap();
    assert!(
        schema.contains("Once the plan is ready, ask Should I kick it off?"),
        "{schema}"
    );
    assert!(schema.contains("drafts [{source: fusion}]"), "{schema}");
}

/// A plan again after an import plans nothing: what the user already
/// imported is never planned twice. That is "already in Macro", not a
/// connection to check, and there is nothing to kick off.
#[test]
fn an_empty_ready_plan_says_nothing_new_not_check_the_connection() {
    let report = NotionImportReport {
        status: Some(RunStatus::Ready),
        on_team: true,
        ..NotionImportReport::default()
    };
    let text = message(NotionImportAction::Plan, &report);
    assert!(text.contains("Nothing new to import"), "{text}");
    assert!(text.contains("already in Macro"), "{text}");
    assert!(
        text.contains("Do not tell them to check their connection"),
        "{text}"
    );
    assert!(!text.contains("Should I kick it off?"), "{text}");
    assert!(!text.contains("PresentReview"), "{text}");
}
