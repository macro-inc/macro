mod fakes;
mod notion_reads;

use std::collections::BTreeMap;
use std::time::Duration;

use call::domain::imports::ImportedCallRecord;
use call::domain::records::ExternalCallId;
use chrono::{TimeZone, Utc};
use import_notion::domain::model::{
    NotionDataSource, NotionId, NotionPage, NotionParent, NotionPropertyKind, NotionPropertySchema,
    NotionUser, NotionValue,
};
use models_databases::{
    CellValue, CellWrite, ColumnId, ColumnKind, EntityKind, EntityRef, RowId, TableId,
};
use uuid::Uuid;

use self::fakes::{
    FakeAccess, FakeGranola, FakeNotion, FakeRepo, FakeTables, FakeTeam, Hook, REFUSED,
};
use super::*;
use crate::domain::columns::TableColumn;
use crate::domain::models::{
    DetachReason, DetachedColumn, GranolaField, SyncFailure, SyncField, SyncStatus,
};
use crate::domain::plan::RowMapping;
use crate::domain::ports::SyncTable;

const ALICE: &str = "macro|alice@example.com";
const BOB: &str = "macro|bob@example.com";
const DATABASE: DatabaseId = DatabaseId::from_uuid(Uuid::from_u128(1));
const STARTER: TableId = TableId::from_uuid(Uuid::from_u128(2));
const SYNC: SyncId = Uuid::from_u128(3);
const KICKOFF_CALL: Uuid = Uuid::from_u128(40);
const REVIEW_CALL: Uuid = Uuid::from_u128(41);
const NOTION_SOURCE: &str = "0123456789abcdef0123456789abcdef";
const TASK_ONE: &str = "11111111111111111111111111111111";
const TASK_TWO: &str = "22222222222222222222222222222222";

type Service =
    DatabaseSyncsServiceImpl<FakeRepo, FakeTables, FakeAccess, FakeGranola, FakeNotion, FakeTeam>;

fn alice() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(ALICE).unwrap()
}

fn alice_edits(database: DatabaseId) -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        alice(),
        &database.to_string(),
        EntityType::Database,
    )
}

fn kickoff() -> ImportedCallRecord {
    ImportedCallRecord {
        id: KICKOFF_CALL,
        title: Some("Kickoff".to_string()),
        started_at: Some(Utc.with_ymd_and_hms(2026, 11, 2, 15, 0, 0).unwrap()),
        ended_at: None,
        attendees: vec!["Alice".to_string(), "Bob".to_string()],
        external_id: ExternalCallId("note_kickoff".to_string()),
        external_url: Some("https://notes.granola.ai/d/kickoff".to_string()),
        summary: Some("Agreed on the plan".to_string()),
        external_updated_at: None,
    }
}

fn review() -> ImportedCallRecord {
    ImportedCallRecord {
        id: REVIEW_CALL,
        title: Some("Review".to_string()),
        started_at: None,
        ended_at: None,
        attendees: vec![],
        external_id: ExternalCallId("note_review".to_string()),
        external_url: None,
        summary: None,
        external_updated_at: None,
    }
}

/// A service over one database Alice can edit, holding a starter table,
/// with Granola connected.
fn service() -> (
    Service,
    FakeRepo,
    FakeTables,
    FakeAccess,
    FakeGranola,
    FakeNotion,
) {
    let repository = FakeRepo::default();
    let tables = FakeTables::default();
    tables.databases.lock().unwrap().insert(
        DATABASE,
        vec![SyncTable {
            id: STARTER,
            name: "Granola meetings".to_string(),
            columns: vec![],
        }],
    );
    let access = FakeAccess::default();
    access
        .editors
        .lock()
        .unwrap()
        .push((ALICE.to_string(), DATABASE));
    let granola = FakeGranola {
        connected: true,
        ..FakeGranola::default()
    };
    let notion = FakeNotion {
        connected: true,
        ..FakeNotion::default()
    };
    let team = FakeTeam {
        members: vec![alice(), MacroUserIdStr::parse_from_str(BOB).unwrap()],
    };
    *tables.ledger.lock().unwrap() = Some(repository.clone());
    (
        DatabaseSyncsServiceImpl::new(
            repository.clone(),
            tables.clone(),
            access.clone(),
            granola.clone(),
            notion.clone(),
            team,
        ),
        repository,
        tables,
        access,
        granola,
        notion,
    )
}

fn column_of(sync: &DatabaseSync, field: GranolaField) -> ColumnId {
    sync.columns
        .iter()
        .find(|column| column.field == SyncField::Granola { field })
        .unwrap()
        .column
}

#[tokio::test]
async fn a_granola_table_mirrors_the_meetings_as_they_change() {
    let (service, repository, tables, _, granola, _) = service();
    granola
        .meetings
        .lock()
        .unwrap()
        .extend([kickoff(), review()]);

    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();
    let table = sync.table_id;
    let schema = tables.databases.lock().unwrap()[&DATABASE].clone();
    assert_eq!(
        schema
            .iter()
            .map(|table| table.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Granola meetings", "Granola meetings 2"]
    );
    assert_eq!(
        schema[1]
            .columns
            .iter()
            .map(|column| (column.name.as_str(), column.kind))
            .collect::<Vec<_>>(),
        vec![
            ("Title", Some(ColumnKind::Text)),
            ("Date", Some(ColumnKind::Date)),
            ("Attendees", Some(ColumnKind::Text)),
            ("Summary", Some(ColumnKind::Text)),
            ("Granola link", Some(ColumnKind::Link)),
            (
                "Call",
                Some(ColumnKind::Entity {
                    target: EntityKind::CallRecord,
                    multi: false
                })
            ),
        ]
    );

    assert!(service.run_due().await.unwrap());
    assert!(!service.run_due().await.unwrap());

    let rows = tables.table_rows(table);
    let kickoff_row = repository
        .rows
        .lock()
        .unwrap()
        .iter()
        .find(|(_, mapping)| mapping.external_id == "note_kickoff")
        .unwrap()
        .1
        .row_id;
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[&kickoff_row],
        vec![
            CellWrite {
                column: column_of(&sync, GranolaField::Title),
                value: CellValue::Text("Kickoff".to_string()),
            },
            CellWrite {
                column: column_of(&sync, GranolaField::Date),
                value: CellValue::Date(Utc.with_ymd_and_hms(2026, 11, 2, 15, 0, 0).unwrap()),
            },
            CellWrite {
                column: column_of(&sync, GranolaField::Attendees),
                value: CellValue::Text("Alice, Bob".to_string()),
            },
            CellWrite {
                column: column_of(&sync, GranolaField::Summary),
                value: CellValue::Text("Agreed on the plan".to_string()),
            },
            CellWrite {
                column: column_of(&sync, GranolaField::Link),
                value: CellValue::Link(vec!["https://notes.granola.ai/d/kickoff".to_string()]),
            },
            CellWrite {
                column: column_of(&sync, GranolaField::Call),
                value: CellValue::Entities(vec![EntityRef {
                    entity_type: EntityKind::CallRecord,
                    entity_id: KICKOFF_CALL.to_string(),
                }]),
            },
        ]
    );

    {
        let mut meetings = granola.meetings.lock().unwrap();
        meetings.retain(|meeting| meeting.id == KICKOFF_CALL);
        meetings[0].title = Some("Kickoff, renamed".to_string());
        meetings[0].summary = None;
    }
    service
        .source_changed(&alice(), SourceKind::GranolaMeetings)
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());

    let rows = tables.table_rows(table);
    assert_eq!(rows.keys().copied().collect::<Vec<_>>(), vec![kickoff_row]);
    assert!(rows[&kickoff_row].contains(&CellWrite {
        column: column_of(&sync, GranolaField::Title),
        value: CellValue::Text("Kickoff, renamed".to_string()),
    }));
    assert!(
        !rows[&kickoff_row]
            .iter()
            .any(|cell| cell.column == column_of(&sync, GranolaField::Summary))
    );
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Synced
    );
}

#[tokio::test]
async fn a_retried_create_answers_the_first_attempts_sync() {
    let (service, repository, tables, _, _, _) = service();
    let create = || NewSync {
        id: SYNC,
        source: SyncSource::GranolaMeetings,
    };

    let first = service
        .create_sync(alice_edits(DATABASE), create())
        .await
        .unwrap();
    let second = service
        .create_sync(alice_edits(DATABASE), create())
        .await
        .unwrap();
    let other = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::NotionDataSource {
                    data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
                },
            },
        )
        .await;

    assert_eq!(first, second);
    assert_eq!(tables.batches.lock().unwrap().len(), 1);
    assert_eq!(repository.syncs.lock().unwrap().len(), 1);
    assert!(matches!(other, Err(DatabaseSyncError::IdTaken)));
}

#[tokio::test]
async fn a_creator_who_lost_access_stops_the_sync_without_writing() {
    let (service, repository, tables, access, granola, _) = service();
    granola.meetings.lock().unwrap().push(kickoff());
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();
    access.editors.lock().unwrap().clear();

    assert!(service.run_due().await.unwrap());

    assert!(tables.table_rows(sync.table_id).is_empty());
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Failed {
            failure: SyncFailure::CreatorLostAccess
        }
    );
    assert_eq!(
        repository.finished.lock().unwrap()[0].next_run_in,
        std::time::Duration::from_secs(15 * 60)
    );
}

#[tokio::test]
async fn a_deleted_column_stops_syncing_while_the_others_keep_going() {
    let (service, repository, tables, _, granola, _) = service();
    granola.meetings.lock().unwrap().push(kickoff());
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();
    let summary = column_of(&sync, GranolaField::Summary);
    tables.databases.lock().unwrap().get_mut(&DATABASE).unwrap()[1]
        .columns
        .retain(|column| column.id != summary);

    assert!(service.run_due().await.unwrap());
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());

    let stored = repository.syncs.lock().unwrap()[0].clone();
    assert_eq!(
        stored.detached_columns,
        vec![DetachedColumn {
            field: SyncField::Granola {
                field: GranolaField::Summary,
            },
            column: summary,
            reason: DetachReason::Deleted,
        }]
    );
    assert_eq!(stored.columns.len(), 5);
    let schema = tables.databases.lock().unwrap()[&DATABASE][1].clone();
    assert_eq!(schema.columns.len(), 5);
    let rows = tables.table_rows(sync.table_id);
    assert_eq!(rows.len(), 1);
    assert!(
        rows.values()
            .next()
            .unwrap()
            .iter()
            .all(|cell| cell.column != summary)
    );
}

#[tokio::test]
async fn an_unfinished_insert_is_resumed_under_its_reserved_ids_without_duplicates() {
    let (service, repository, tables, _, granola, _) = service();
    granola
        .meetings
        .lock()
        .unwrap()
        .extend([kickoff(), review()]);
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();
    // A run reserved both ids, and only the kickoff's insert committed.
    let kickoff_row = RowId::from_uuid(Uuid::from_u128(900));
    let review_row = RowId::from_uuid(Uuid::from_u128(901));
    repository.rows.lock().unwrap().extend([
        (
            SYNC,
            RowMapping {
                external_id: "note_kickoff".to_string(),
                row_id: kickoff_row,
                fingerprint: None,
                refused_at: None,
                revision: None,
                seen_generation: 0,
                deferred: false,
            },
        ),
        (
            SYNC,
            RowMapping {
                external_id: "note_review".to_string(),
                row_id: review_row,
                fingerprint: None,
                refused_at: None,
                revision: None,
                seen_generation: 0,
                deferred: false,
            },
        ),
    ]);
    tables.rows.lock().unwrap().insert(
        kickoff_row,
        (
            sync.table_id,
            vec![CellWrite {
                column: column_of(&sync, GranolaField::Title),
                value: CellValue::Text("Kickoff".to_string()),
            }],
        ),
    );

    assert!(service.run_due().await.unwrap());

    let mut rows: Vec<RowId> = tables.table_rows(sync.table_id).into_keys().collect();
    rows.sort();
    assert_eq!(rows, vec![kickoff_row, review_row]);
    assert!(
        repository
            .rows
            .lock()
            .unwrap()
            .iter()
            .all(|(_, mapping)| mapping.fingerprint.is_some())
    );
}

#[tokio::test]
async fn a_refused_row_is_left_for_the_next_run_and_the_rest_are_written() {
    let (service, repository, tables, _, granola, _) = service();
    let mut refused = review();
    refused.title = Some(REFUSED.to_string());
    granola
        .meetings
        .lock()
        .unwrap()
        .extend([kickoff(), refused]);
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();

    assert!(service.run_due().await.unwrap());

    assert_eq!(tables.table_rows(sync.table_id).len(), 1);
    let mut recorded: Vec<(String, bool)> = repository
        .rows
        .lock()
        .unwrap()
        .iter()
        .map(|(_, mapping)| (mapping.external_id.clone(), mapping.refused_at.is_some()))
        .collect();
    recorded.sort();
    assert_eq!(
        recorded,
        vec![
            ("note_kickoff".to_string(), false),
            ("note_review".to_string(), true),
        ]
    );
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Partial {
            skipped_rows: 1,
            read_complete: true
        }
    );
}

fn refused_meeting(n: u128) -> ImportedCallRecord {
    ImportedCallRecord {
        id: Uuid::from_u128(1_000 + n),
        title: Some(REFUSED.to_string()),
        external_id: ExternalCallId(format!("note_refused_{n:02}")),
        ..review()
    }
}

fn granola_sync() -> NewSync {
    NewSync {
        id: SYNC,
        source: SyncSource::GranolaMeetings,
    }
}

/// Run the sync once more, and how many refusals that run met.
async fn run_again(service: &Service, tables: &FakeTables) -> usize {
    let before = *tables.refusals.lock().unwrap();
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());
    *tables.refusals.lock().unwrap() - before
}

fn sync_status(repository: &FakeRepo) -> SyncStatus {
    repository.syncs.lock().unwrap()[0].status
}

#[tokio::test]
async fn a_refused_update_whose_source_goes_back_to_what_was_written_is_settled() {
    let (service, repository, tables, _, granola, _) = service();
    granola.meetings.lock().unwrap().push(kickoff());
    service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());

    granola.meetings.lock().unwrap()[0].title = Some(REFUSED.to_string());
    assert_eq!(run_again(&service, &tables).await, 1);
    assert_eq!(
        sync_status(&repository),
        SyncStatus::Partial {
            skipped_rows: 1,
            read_complete: true
        }
    );

    // The source goes back to the title already in the table: nothing to
    // write, and nothing left refused.
    granola.meetings.lock().unwrap()[0].title = kickoff().title;
    assert_eq!(run_again(&service, &tables).await, 0);
    assert_eq!(sync_status(&repository), SyncStatus::Synced);
    assert!(
        repository
            .rows
            .lock()
            .unwrap()
            .iter()
            .all(|(_, mapping)| mapping.refused_at.is_none())
    );
}

#[tokio::test]
async fn updates_left_untried_after_the_refusal_budget_count_until_written() {
    let (service, repository, tables, _, granola, _) = service();
    let meeting = |n: u128, title: &str| ImportedCallRecord {
        id: Uuid::from_u128(2_000 + n),
        title: Some(title.to_string()),
        external_id: ExternalCallId(format!("note_{n:02}")),
        ..review()
    };
    granola
        .meetings
        .lock()
        .unwrap()
        .extend((0..17).map(|n| meeting(n, &format!("Meeting {n}"))));
    service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());
    assert_eq!(sync_status(&repository), SyncStatus::Synced);

    // Sixteen updates the table refuses, ahead of a valid one in the same
    // batch: the valid one is left untried.
    {
        let mut meetings = granola.meetings.lock().unwrap();
        for meeting in meetings.iter_mut().take(16) {
            meeting.title = Some(REFUSED.to_string());
        }
        meetings[16].title = Some("Meeting 16, renamed".to_string());
    }
    assert_eq!(run_again(&service, &tables).await, 16);
    assert_eq!(
        sync_status(&repository),
        SyncStatus::Partial {
            skipped_rows: 17,
            read_complete: true
        }
    );

    // Once the table takes them, everything is written.
    {
        let mut meetings = granola.meetings.lock().unwrap();
        for (n, meeting) in meetings.iter_mut().take(16).enumerate() {
            meeting.title = Some(format!("Meeting {n}, fixed"));
        }
    }
    run_again(&service, &tables).await;
    run_again(&service, &tables).await;
    assert_eq!(sync_status(&repository), SyncStatus::Synced);
}

#[tokio::test]
async fn rows_the_table_keeps_refusing_never_hold_back_new_rows_for_long() {
    let (service, repository, tables, _, granola, _) = service();
    granola
        .meetings
        .lock()
        .unwrap()
        .extend((0..40).map(refused_meeting));
    granola.meetings.lock().unwrap().push(kickoff());
    let sync = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();

    // Each run meets at most 16 refusals; rows behind them wait a run, and
    // rows refused before go after every new row.
    assert!(service.run_due().await.unwrap());
    assert_eq!(*tables.refusals.lock().unwrap(), 16);
    assert!(tables.table_rows(sync.table_id).is_empty());
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Partial {
            skipped_rows: 41,
            read_complete: true
        }
    );
    assert_eq!(run_again(&service, &tables).await, 16 + 16);
    assert_eq!(run_again(&service, &tables).await, 8 + 16);
    assert_eq!(tables.table_rows(sync.table_id).len(), 1);
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Partial {
            skipped_rows: 40,
            read_complete: true
        }
    );

    // A new row is written in the run that first sees it.
    granola.meetings.lock().unwrap().insert(0, review());
    assert_eq!(run_again(&service, &tables).await, 16);
    assert_eq!(tables.table_rows(sync.table_id).len(), 2);
}

#[tokio::test]
async fn a_row_the_table_stops_refusing_is_written_within_a_few_runs() {
    let (service, repository, tables, _, granola, _) = service();
    granola
        .meetings
        .lock()
        .unwrap()
        .extend((0..40).map(refused_meeting));
    let sync = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());
    run_again(&service, &tables).await;
    run_again(&service, &tables).await;
    assert!(
        repository
            .rows
            .lock()
            .unwrap()
            .iter()
            .all(|(_, mapping)| mapping.refused_at.is_some())
    );

    // The row refused last, so tried last, now fits.
    let healed = granola
        .meetings
        .lock()
        .unwrap()
        .iter_mut()
        .find(|meeting| meeting.external_id.0 == "note_refused_39")
        .map(|meeting| {
            meeting.title = Some("Fits now".to_string());
            meeting.id
        })
        .unwrap();

    let mut runs = 0;
    while !tables.table_rows(sync.table_id).values().any(|cells| {
        cells.contains(&CellWrite {
            column: column_of(&sync, GranolaField::Title),
            value: CellValue::Text("Fits now".to_string()),
        })
    }) {
        runs += 1;
        assert!(
            runs <= 3,
            "the healed row waited more than 40 / 16 + 1 runs"
        );
        assert!(run_again(&service, &tables).await <= 16);
    }
    assert_eq!(tables.table_rows(sync.table_id).len(), 1);
    let _ = healed;
}

#[tokio::test]
async fn a_refused_update_waits_behind_the_other_writes_and_recovers() {
    let (service, repository, tables, _, granola, _) = service();
    granola
        .meetings
        .lock()
        .unwrap()
        .extend([kickoff(), review()]);
    let sync = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());
    let title = column_of(&sync, GranolaField::Title);
    let row_of = |external_id: &str| {
        repository
            .rows
            .lock()
            .unwrap()
            .iter()
            .find(|(_, mapping)| mapping.external_id == external_id)
            .unwrap()
            .1
            .row_id
    };
    let (kickoff_row, review_row) = (row_of("note_kickoff"), row_of("note_review"));

    // The kickoff's update is refused; the review's still lands.
    {
        let mut meetings = granola.meetings.lock().unwrap();
        meetings[0].title = Some(REFUSED.to_string());
        meetings[1].title = Some("Review, renamed".to_string());
    }
    assert_eq!(run_again(&service, &tables).await, 1);
    let rows = tables.table_rows(sync.table_id);
    assert!(rows[&kickoff_row].contains(&CellWrite {
        column: title,
        value: CellValue::Text("Kickoff".to_string()),
    }));
    assert!(rows[&review_row].contains(&CellWrite {
        column: title,
        value: CellValue::Text("Review, renamed".to_string()),
    }));

    // Next run: the review changes again and the kickoff is still refused.
    // The review's update goes first, then the kickoff's retry.
    granola.meetings.lock().unwrap()[1].title = Some("Review, again".to_string());
    let batches_before = tables.batches.lock().unwrap().len();
    assert_eq!(run_again(&service, &tables).await, 1);
    let batches = tables.batches.lock().unwrap()[batches_before..].to_vec();
    assert_eq!(batches.len(), 1, "only the review's update was applied");
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Partial {
            skipped_rows: 1,
            read_complete: true
        }
    );

    // Once it fits, the kickoff is written and the sync is whole.
    granola.meetings.lock().unwrap()[0].title = Some("Kickoff, fixed".to_string());
    assert_eq!(run_again(&service, &tables).await, 0);
    assert!(
        tables.table_rows(sync.table_id)[&kickoff_row].contains(&CellWrite {
            column: title,
            value: CellValue::Text("Kickoff, fixed".to_string()),
        })
    );
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Synced
    );
}

#[tokio::test]
async fn a_run_that_lost_its_lease_writes_nothing_more() {
    let (service, repository, tables, _, granola, _) = service();
    granola
        .meetings
        .lock()
        .unwrap()
        .extend([kickoff(), review()]);
    let sync = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();

    // Another worker takes the sync over as soon as this run's insert
    // commits (it could not before: the write holds the sync's row).
    let leases = repository.leases.clone();
    *tables.after_apply.lock().unwrap() = Some(Hook(Box::new(move || {
        leases.lock().unwrap().insert(SYNC, Uuid::from_u128(78));
    })));
    assert!(service.run_due().await.unwrap());

    assert_eq!(tables.table_rows(sync.table_id).len(), 2);
    assert!(
        repository
            .rows
            .lock()
            .unwrap()
            .iter()
            .all(|(_, mapping)| mapping.fingerprint.is_some()),
        "the insert was recorded in its own transaction"
    );
    assert!(
        repository.finished.lock().unwrap().is_empty(),
        "the run stopped at its next write"
    );

    // A sync deleted mid-run stops the run before its next write.
    let (service, repository, tables, _, granola, _) = self::service();
    granola.meetings.lock().unwrap().push(kickoff());
    service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();
    granola.meetings.lock().unwrap().push(review());
    let syncs = repository.syncs.clone();
    *tables.after_apply.lock().unwrap() = Some(Hook(Box::new(move || {
        syncs.lock().unwrap().clear();
    })));
    let batches_before = tables.batches.lock().unwrap().len();
    assert!(service.run_due().await.unwrap());
    assert_eq!(tables.batches.lock().unwrap().len(), batches_before + 1);
    assert!(repository.finished.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_creator_who_loses_access_while_the_source_is_read_writes_nothing() {
    let (service, repository, tables, access, granola, _) = service();
    granola.meetings.lock().unwrap().push(kickoff());
    service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();
    let batches = tables.batches.lock().unwrap().len();
    // The owner removes Alice while the run reads her meetings, after it
    // checked her access.
    let editors = access.editors.clone();
    *granola.during_read.lock().unwrap() = Some(Hook(Box::new(move || {
        editors.lock().unwrap().clear();
    })));

    assert!(service.run_due().await.unwrap());

    assert_eq!(tables.batches.lock().unwrap().len(), batches);
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Failed {
            failure: SyncFailure::CreatorLostAccess
        }
    );
}

#[tokio::test]
async fn a_table_name_another_table_takes_meanwhile_is_picked_again_and_never_shown() {
    let (service, _, tables, _, _, _) = service();
    *tables.taken_names.lock().unwrap() = 1;

    let sync = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();
    assert!(
        tables.databases.lock().unwrap()[&DATABASE]
            .iter()
            .any(|table| table.id == sync.table_id)
    );

    // Taken every time: the error says what failed, not the name.
    let (service, _, tables, _, _, _) = self::service();
    *tables.taken_names.lock().unwrap() = usize::MAX;
    let refused = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap_err();
    assert!(
        matches!(refused, DatabaseSyncError::Database(_)),
        "{refused:?}"
    );
    assert!(
        !refused.to_string().contains("Granola meetings"),
        "{refused}"
    );
}

#[tokio::test]
async fn a_create_stopped_by_its_id_while_it_makes_its_table_writes_nothing() {
    let (service, repository, tables, _, _, _) = service();
    let held = fakes::HeldApply::default();
    // The create has its claim and is about to write its table.
    *tables.hold_next_apply.lock().unwrap() = Some(held.clone());

    let (created, stopped) = tokio::join!(
        service.create_sync(alice_edits(DATABASE), granola_sync()),
        async {
            held.reached.notified().await;
            let stopped = service.delete_sync(alice_edits(DATABASE), SYNC).await;
            held.release.notify_one();
            stopped
        },
    );

    assert!(stopped.is_ok(), "{stopped:?}");
    assert!(
        matches!(created, Err(DatabaseSyncError::ClaimEnded)),
        "{created:?}"
    );
    assert!(tables.batches.lock().unwrap().is_empty());
    assert!(repository.syncs.lock().unwrap().is_empty());
    assert!(repository.claims.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_create_for_a_source_the_database_already_syncs_answers_that_sync() {
    let (service, repository, tables, _, _, _) = service();
    let first = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();

    let again = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: Uuid::from_u128(30),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();

    assert_eq!(again, first);
    assert_eq!(tables.batches.lock().unwrap().len(), 1);
    assert_eq!(repository.syncs.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_retried_create_after_its_sync_was_stopped_and_replaced_answers_the_replacement() {
    let (service, repository, tables, _, _, _) = service();
    service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();
    assert!(repository.delete_sync(DATABASE, SYNC).await.unwrap());
    let replacement = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: Uuid::from_u128(31),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();

    // The first create's response was lost; its retry comes in now.
    let retried = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();

    assert_eq!(retried, replacement);
    assert_eq!(tables.batches.lock().unwrap().len(), 2);
    assert_eq!(repository.syncs.lock().unwrap().len(), 1);
}

fn notion_page(id: &str, title: &str, status: &str, owner: &str) -> NotionPage {
    NotionPage {
        id: NotionId::parse(id).unwrap(),
        title: title.to_string(),
        url: format!("https://www.notion.so/{id}"),
        parent: NotionParent::Other,
        last_edited: Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
        created: Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
        in_trash: false,
        properties: BTreeMap::from([
            (
                "Status".to_string(),
                NotionValue::Option(status.to_string().into()),
            ),
            (
                "Owner".to_string(),
                NotionValue::People(vec![NotionId::parse(owner).unwrap()]),
            ),
        ]),
    }
}

fn tasks_source(properties: Vec<NotionPropertySchema>) -> NotionDataSource {
    NotionDataSource {
        id: NotionId::parse(NOTION_SOURCE).unwrap(),
        database_id: NotionId::parse(NOTION_SOURCE).unwrap(),
        title: "Tasks".to_string(),
        database_parent: NotionParent::Workspace,
        in_trash: false,
        properties,
    }
}

#[tokio::test]
async fn a_create_finishes_the_table_another_create_claimed_and_is_still_making() {
    let (service, repository, tables, _, _, _) = service();
    let held = fakes::HeldApply::default();
    // The first create stops inside its table write until released.
    *tables.hold_next_apply.lock().unwrap() = Some(held.clone());
    let second = NewSync {
        id: Uuid::from_u128(32),
        source: SyncSource::GranolaMeetings,
    };

    let (first, second) = tokio::join!(
        service.create_sync(alice_edits(DATABASE), granola_sync()),
        async {
            held.reached.notified().await;
            let second = service.create_sync(alice_edits(DATABASE), second).await;
            held.release.notify_one();
            second
        },
    );

    let (first, second) = (first.unwrap(), second.unwrap());
    assert_eq!(first, second);
    assert_eq!(second.id, SYNC);
    assert_eq!(tables.batches.lock().unwrap().len(), 1);
    assert_eq!(repository.syncs.lock().unwrap().len(), 1);
    assert!(repository.claims.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_create_that_stopped_after_making_its_table_is_finished_by_the_next_one() {
    let (service, repository, tables, _, _, _) = service();
    // The table commits, then the store fails, as when the process stops
    // between the two.
    *repository.fail_next_finish.lock().unwrap() = true;
    let stopped = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await;
    assert!(stopped.is_err(), "{stopped:?}");

    let next = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: Uuid::from_u128(32),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();

    assert_eq!(next.id, SYNC);
    assert_eq!(next.table_id, crate::domain::source::table_id(SYNC));
    assert_eq!(tables.batches.lock().unwrap().len(), 1);
    assert_eq!(repository.syncs.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn each_editor_syncs_their_own_granola_meetings_into_one_database() {
    let (service, repository, tables, access, _, _) = service();
    access
        .editors
        .lock()
        .unwrap()
        .push((BOB.to_string(), DATABASE));
    let alices = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await
        .unwrap();

    let bobs = service
        .create_sync(
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                MacroUserIdStr::parse_from_str(BOB).unwrap(),
                &DATABASE.to_string(),
                EntityType::Database,
            ),
            NewSync {
                id: Uuid::from_u128(33),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();

    assert_ne!(bobs.id, alices.id);
    assert_eq!(bobs.created_by.as_ref(), BOB);
    assert_eq!(tables.batches.lock().unwrap().len(), 2);
    assert_eq!(repository.syncs.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_notion_data_source_is_one_source_however_its_id_is_written() {
    let (service, repository, _, _, _, notion) = service();
    *notion.source.lock().unwrap() = Some(tasks_source(vec![]));
    let undashed = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::NotionDataSource {
                    data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
                },
            },
        )
        .await
        .unwrap();

    let dashed = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: Uuid::from_u128(34),
                source: SyncSource::NotionDataSource {
                    data_source_id: NotionId::parse("01234567-89AB-CDEF-0123-456789ABCDEF")
                        .unwrap(),
                },
            },
        )
        .await
        .unwrap();

    assert_eq!(dashed, undashed);
    assert_eq!(repository.syncs.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_notion_table_follows_new_properties_and_never_deletes_on_a_cut_off_read() {
    let (service, repository, tables, _, _, notion) = service();
    let bob_notion = "b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0";
    let title = NotionPropertySchema {
        id: "title".to_string(),
        name: "Name".to_string(),
        kind: NotionPropertyKind::Title,
    };
    let status = NotionPropertySchema {
        id: "st".to_string(),
        name: "Status".to_string(),
        kind: NotionPropertyKind::Status {
            options: vec![import_notion::domain::model::NotionOption {
                id: "o1".to_string(),
                name: "Doing".to_string(),
                color: "blue".to_string(),
            }],
        },
    };
    let owner = NotionPropertySchema {
        id: "ow".to_string(),
        name: "Owner".to_string(),
        kind: NotionPropertyKind::People,
    };
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title.clone(), status.clone()]));
    notion.rows.lock().unwrap().extend([
        notion_page(TASK_ONE, "Write the plan", "Doing", bob_notion),
        notion_page(TASK_TWO, "Ship it", "Doing", bob_notion),
    ]);
    notion.users.lock().unwrap().push(NotionUser {
        id: NotionId::parse(bob_notion).unwrap(),
        name: Some("Bob".to_string()),
        email: Some("Bob@Example.com".to_string()),
    });
    let source = SyncSource::NotionDataSource {
        data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
    };

    let sync = service
        .create_sync(alice_edits(DATABASE), NewSync { id: SYNC, source })
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());
    assert_eq!(tables.table_rows(sync.table_id).len(), 2);

    // Notion gains an owner property, loses a row, and cuts the read off.
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title, status, owner]));
    notion.rows.lock().unwrap().truncate(1);
    *notion.truncated.lock().unwrap() = true;
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());

    let table = tables.databases.lock().unwrap()[&DATABASE][1].clone();
    assert_eq!(
        table
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Name", "Status", "Owner"]
    );
    let owner_column = table.columns[2].id;
    let rows = tables.table_rows(sync.table_id);
    assert_eq!(rows.len(), 2);
    let task_one_row = repository
        .rows
        .lock()
        .unwrap()
        .iter()
        .find(|(_, mapping)| mapping.external_id == TASK_ONE)
        .unwrap()
        .1
        .row_id;
    assert!(rows[&task_one_row].contains(&CellWrite {
        column: owner_column,
        value: CellValue::Entities(vec![EntityRef {
            entity_type: EntityKind::User,
            entity_id: BOB.to_string(),
        }]),
    }));

    // A complete read removes the row Notion lost.
    *notion.truncated.lock().unwrap() = false;
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());
    assert_eq!(
        tables
            .table_rows(sync.table_id)
            .into_keys()
            .collect::<Vec<_>>(),
        vec![task_one_row]
    );
}

#[tokio::test]
async fn a_property_added_while_a_create_was_cut_off_syncs_on_the_first_run() {
    let (service, repository, tables, _, _, notion) = service();
    let title = NotionPropertySchema {
        id: "title".to_string(),
        name: "Name".to_string(),
        kind: NotionPropertyKind::Title,
    };
    let status = NotionPropertySchema {
        id: "st".to_string(),
        name: "Status".to_string(),
        kind: NotionPropertyKind::Status {
            options: vec![import_notion::domain::model::NotionOption {
                id: "o1".to_string(),
                name: "Doing".to_string(),
                color: "blue".to_string(),
            }],
        },
    };
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title.clone()]));
    notion.rows.lock().unwrap().push(notion_page(
        TASK_ONE,
        "Write the plan",
        "Doing",
        "b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0",
    ));
    let source = SyncSource::NotionDataSource {
        data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
    };
    // The table commits with the title column, then the create stops.
    *repository.fail_next_finish.lock().unwrap() = true;
    let stopped = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: source.clone(),
            },
        )
        .await;
    assert!(stopped.is_err(), "{stopped:?}");

    // Notion gains a status property before the next create finishes it.
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title, status]));
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: Uuid::from_u128(35),
                source,
            },
        )
        .await
        .unwrap();
    assert_eq!(sync.id, SYNC);
    assert!(service.run_due().await.unwrap());

    let table = tables.databases.lock().unwrap()[&DATABASE][1].clone();
    assert_eq!(
        table
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Name", "Status"]
    );
    let status_column = table.columns[1].id;
    let rows = tables.table_rows(sync.table_id);
    assert_eq!(rows.len(), 1);
    assert!(
        rows.values()
            .next()
            .unwrap()
            .iter()
            .any(|cell| cell.column == status_column),
        "{rows:?}"
    );
    let stored = repository.syncs.lock().unwrap()[0].clone();
    assert!(stored.detached_columns.is_empty(), "{stored:?}");
}

#[tokio::test]
async fn a_select_option_added_in_macro_under_the_same_label_is_reused() {
    let (service, _, tables, _, _, notion) = service();
    let status = NotionPropertySchema {
        id: "st".to_string(),
        name: "Status".to_string(),
        kind: NotionPropertyKind::Select { options: vec![] },
    };
    *notion.source.lock().unwrap() = Some(tasks_source(vec![status.clone()]));
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::NotionDataSource {
                    data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
                },
            },
        )
        .await
        .unwrap();
    let column = sync.columns[0].column;
    let macro_done = models_databases::OptionId::from_uuid(Uuid::from_u128(700));
    tables.databases.lock().unwrap().get_mut(&DATABASE).unwrap()[1].columns[0]
        .options
        .push((macro_done, "done".to_string()));
    *notion.source.lock().unwrap() = Some(tasks_source(vec![NotionPropertySchema {
        kind: NotionPropertyKind::Select {
            options: vec![import_notion::domain::model::NotionOption {
                id: "o1".to_string(),
                name: "Done".to_string(),
                color: "green".to_string(),
            }],
        },
        ..status
    }]));
    let mut page = notion_page(TASK_ONE, "", "Done", TASK_TWO);
    page.properties.remove("Owner");
    notion.rows.lock().unwrap().push(page);

    assert!(service.run_due().await.unwrap());

    let table = tables.databases.lock().unwrap()[&DATABASE][1].clone();
    assert_eq!(
        table.columns,
        vec![TableColumn {
            id: column,
            name: "Status".to_string(),
            kind: Some(ColumnKind::Select { multi: false }),
            options: vec![(macro_done, "done".to_string())],
        }]
    );
    assert_eq!(
        tables
            .table_rows(sync.table_id)
            .into_values()
            .collect::<Vec<_>>(),
        vec![vec![CellWrite {
            column,
            value: CellValue::Options(vec![models_databases::OptionRef::Id(macro_done)]),
        }]]
    );
}

#[tokio::test]
async fn a_source_that_is_not_connected_creates_nothing() {
    let (mut service, repository, tables, _, _, _) = service();
    service.notion = FakeNotion::default();

    let created = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::NotionDataSource {
                    data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
                },
            },
        )
        .await;
    let sources = service.sources(&alice()).await.unwrap();

    assert!(matches!(
        created,
        Err(DatabaseSyncError::SourceDisconnected)
    ));
    assert!(tables.batches.lock().unwrap().is_empty());
    assert!(repository.syncs.lock().unwrap().is_empty());
    assert_eq!(
        sources,
        AvailableSources {
            granola: GranolaAvailability { connected: true },
            notion: NotionAvailability {
                connected: false,
                data_sources: vec![],
            },
        }
    );
}

#[tokio::test]
async fn sources_list_the_notion_data_sources_the_connection_reads() {
    let (service, _, _, _, _, notion) = service();
    *notion.source.lock().unwrap() = Some(tasks_source(vec![]));

    let sources = service.sources(&alice()).await.unwrap();

    assert_eq!(
        sources.notion,
        NotionAvailability {
            connected: true,
            data_sources: vec![NotionDataSourceSummary {
                id: NotionId::parse(NOTION_SOURCE).unwrap(),
                title: "Tasks".to_string(),
            }],
        }
    );
}

#[tokio::test]
async fn an_unreadable_notion_row_keeps_the_rows_notion_did_not_list() {
    let (service, repository, tables, _, _, notion) = service();
    *notion.source.lock().unwrap() = Some(tasks_source(vec![NotionPropertySchema {
        id: "title".to_string(),
        name: "Name".to_string(),
        kind: NotionPropertyKind::Title,
    }]));
    notion.rows.lock().unwrap().extend([
        notion_page(TASK_ONE, "Write the plan", "Doing", TASK_TWO),
        notion_page(TASK_TWO, "Ship it", "Doing", TASK_TWO),
    ]);
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::NotionDataSource {
                    data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
                },
            },
        )
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());

    // One row comes back unreadable: the read is not whole, so nothing goes.
    notion.rows.lock().unwrap().truncate(1);
    *notion.unread.lock().unwrap() = 1;
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());

    assert_eq!(tables.table_rows(sync.table_id).len(), 2);
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Partial {
            skipped_rows: 0,
            read_complete: false
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_long_notion_read_writes_what_it_read_and_the_next_run_resumes() {
    let (mut service, repository, tables, _, _, mut notion) = service();
    notion.page_size = Some(1);
    service.notion = notion.clone();
    *notion.source.lock().unwrap() = Some(tasks_source(vec![NotionPropertySchema {
        id: "title".to_string(),
        name: "Name".to_string(),
        kind: NotionPropertyKind::Title,
    }]));
    let three = "33333333333333333333333333333333";
    notion.rows.lock().unwrap().extend([
        notion_page(TASK_ONE, "One", "Doing", TASK_TWO),
        notion_page(TASK_TWO, "Two", "Doing", TASK_TWO),
        notion_page(three, "Three", "Doing", TASK_TWO),
    ]);
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::NotionDataSource {
                    data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
                },
            },
        )
        .await
        .unwrap();
    // Each page takes just under half the read budget, so a run reads two
    // and is cut off reading the third.
    *notion.page_delay.lock().unwrap() = READ_BUDGET / 2 - Duration::from_secs(1);

    assert!(service.run_due().await.unwrap());
    assert_eq!(tables.table_rows(sync.table_id).len(), 2);
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Partial {
            skipped_rows: 0,
            read_complete: false
        }
    );

    // The next run resumes where the first stopped, and still deletes
    // nothing: it did not see the first rows.
    assert!(service.run_due().await.unwrap());
    assert_eq!(
        *repository.claimed_cursors.lock().unwrap(),
        vec![None, Some(r#"{"page":"2"}"#.to_string())]
    );
    assert_eq!(tables.table_rows(sync.table_id).len(), 3);

    // A read that fits is whole again.
    *notion.page_delay.lock().unwrap() = Duration::ZERO;
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Synced
    );
}

#[tokio::test]
async fn notion_people_stay_as_they_are_while_the_directory_is_unreadable() {
    let (service, repository, tables, _, _, notion) = service();
    let bob_notion = "b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0";
    *notion.source.lock().unwrap() = Some(tasks_source(vec![
        NotionPropertySchema {
            id: "title".to_string(),
            name: "Name".to_string(),
            kind: NotionPropertyKind::Title,
        },
        NotionPropertySchema {
            id: "ow".to_string(),
            name: "Owner".to_string(),
            kind: NotionPropertyKind::People,
        },
    ]));
    notion
        .rows
        .lock()
        .unwrap()
        .push(notion_page(TASK_ONE, "Write the plan", "Doing", bob_notion));
    notion.users.lock().unwrap().push(NotionUser {
        id: NotionId::parse(bob_notion).unwrap(),
        name: Some("Bob".to_string()),
        email: Some("bob@example.com".to_string()),
    });
    let sync = service
        .create_sync(
            alice_edits(DATABASE),
            NewSync {
                id: SYNC,
                source: SyncSource::NotionDataSource {
                    data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
                },
            },
        )
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());
    let owner = CellWrite {
        column: sync.columns[1].column,
        value: CellValue::Entities(vec![EntityRef {
            entity_type: EntityKind::User,
            entity_id: BOB.to_string(),
        }]),
    };
    assert!(
        tables
            .table_rows(sync.table_id)
            .values()
            .next()
            .unwrap()
            .contains(&owner)
    );

    *notion.users_forbidden.lock().unwrap() = true;
    notion.rows.lock().unwrap()[0].title = "Write the plan, v2".to_string();
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());

    let cells = tables
        .table_rows(sync.table_id)
        .into_values()
        .next()
        .unwrap();
    assert!(cells.contains(&owner), "{cells:?}");
    assert!(cells.contains(&CellWrite {
        column: sync.columns[0].column,
        value: CellValue::Text("Write the plan, v2".to_string()),
    }));
    assert_eq!(
        repository.syncs.lock().unwrap()[0].status,
        SyncStatus::Synced
    );
}

#[tokio::test]
async fn a_create_whose_id_another_creator_stored_meanwhile_stores_nothing() {
    let (service, repository, tables, _, _, _) = service();
    // Another writer stores someone else's sync under the claimed id
    // before the finish, with the table this attempt made.
    *repository.racing_sync.lock().unwrap() = Some(NewSyncRecord {
        id: SYNC,
        database_id: DATABASE,
        table_id: crate::domain::source::table_id(SYNC),
        created_by: MacroUserIdStr::parse_from_str(BOB).unwrap(),
        source: SyncSource::GranolaMeetings,
        columns: vec![],
    });

    let created = service
        .create_sync(alice_edits(DATABASE), granola_sync())
        .await;

    assert!(
        matches!(created, Err(DatabaseSyncError::ClaimEnded)),
        "{created:?}"
    );
    assert_eq!(tables.batches.lock().unwrap().len(), 1);
    let syncs = repository.syncs.lock().unwrap();
    assert_eq!(syncs.len(), 1);
    assert_eq!(syncs[0].created_by.as_ref(), BOB);
}

#[tokio::test]
async fn sources_answer_a_rate_limit_as_one() {
    let (service, _, _, _, _, notion) = service();
    *notion.rate_limited.lock().unwrap() = true;

    let sources = service.sources(&alice()).await;

    assert!(
        matches!(
            sources,
            Err(DatabaseSyncError::RateLimited { retry_after: Some(delay) })
                if delay == Duration::from_secs(20)
        ),
        "{sources:?}"
    );
}
