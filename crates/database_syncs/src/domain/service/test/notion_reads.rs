//! Notion reads across runs: budgets, checkpoints, failures, scans that
//! span runs, people Notion cannot place, and stale reads.

use super::*;

const THREE: &str = "33333333333333333333333333333333";
const FOUR: &str = "44444444444444444444444444444444";
const BOB_NOTION: &str = "b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0";
const GUEST_NOTION: &str = "c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0";
const NO_EMAIL_NOTION: &str = "d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0";

fn title_property() -> NotionPropertySchema {
    NotionPropertySchema {
        id: "title".to_string(),
        name: "Name".to_string(),
        kind: NotionPropertyKind::Title,
    }
}

fn notion_sync() -> NewSync {
    NewSync {
        id: SYNC,
        source: SyncSource::NotionDataSource {
            data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
        },
    }
}

/// A service whose Notion pages hold `page_size` rows each.
fn paged(page_size: Option<usize>) -> (Service, FakeRepo, FakeTables, FakeNotion) {
    let (mut service, repository, tables, _, _, mut notion) = service();
    notion.page_size = page_size;
    service.notion = notion.clone();
    (service, repository, tables, notion)
}

fn titles(tables: &FakeTables, sync: &DatabaseSync) -> Vec<String> {
    let mut titles: Vec<String> = tables
        .table_rows(sync.table_id)
        .into_values()
        .filter_map(|cells| {
            cells.into_iter().find_map(|cell| match cell.value {
                CellValue::Text(text) if cell.column == sync.columns[0].column => Some(text),
                _ => None,
            })
        })
        .collect();
    titles.sort();
    titles
}

fn status(repository: &FakeRepo) -> SyncStatus {
    repository.syncs.lock().unwrap()[0].status.clone()
}

#[tokio::test(start_paused = true)]
async fn a_costly_page_is_checkpointed_between_its_rows_and_never_read_twice() {
    let (service, repository, tables, notion) = paged(None);
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title_property()]));
    notion.rows.lock().unwrap().extend([
        notion_page(TASK_ONE, "One", "Doing", TASK_TWO),
        notion_page(TASK_TWO, "Two", "Doing", TASK_TWO),
        notion_page(THREE, "Three", "Doing", TASK_TWO),
    ]);
    let sync = service
        .create_sync(alice_edits(DATABASE), notion_sync())
        .await
        .unwrap();
    // One page of three rows, each with two cut-off references that take a
    // third of the read budget each: the page alone takes twice the budget.
    let referenced = vec![
        NotionId::parse(TASK_ONE).unwrap(),
        NotionId::parse(TASK_TWO).unwrap(),
    ];
    notion.cut_relations.lock().unwrap().extend(
        [TASK_ONE, TASK_TWO, THREE].map(|id| (NotionId::parse(id).unwrap(), referenced.clone())),
    );
    *notion.reference_delay.lock().unwrap() = READ_BUDGET / 3;

    assert!(service.run_due().await.unwrap());
    assert_eq!(titles(&tables, &sync), vec!["One"]);
    assert_eq!(
        status(&repository),
        SyncStatus::Partial {
            skipped_rows: 0,
            read_complete: false
        }
    );

    assert!(service.run_due().await.unwrap());
    assert!(service.run_due().await.unwrap());
    assert_eq!(titles(&tables, &sync), vec!["One", "Three", "Two"]);
    assert_eq!(
        *repository.claimed_cursors.lock().unwrap(),
        vec![
            None,
            Some(format!(r#"{{"done":["{TASK_ONE}"]}}"#)),
            Some(format!(r#"{{"done":["{TASK_ONE}","{TASK_TWO}"]}}"#)),
        ]
    );
    // Six reads for the three rows, plus the one each of the first two runs
    // spent on a row it then left: a row read is never read again.
    assert_eq!(*notion.reference_reads.lock().unwrap(), 8);
    assert_eq!(status(&repository), SyncStatus::Synced);
}

#[tokio::test(start_paused = true)]
async fn a_transient_failure_after_progress_keeps_where_the_read_got_to() {
    let (service, repository, tables, notion) = paged(Some(1));
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title_property()]));
    notion.rows.lock().unwrap().extend([
        notion_page(TASK_ONE, "One", "Doing", TASK_TWO),
        notion_page(TASK_TWO, "Two", "Doing", TASK_TWO),
        notion_page(THREE, "Three", "Doing", TASK_TWO),
    ]);
    let sync = service
        .create_sync(alice_edits(DATABASE), notion_sync())
        .await
        .unwrap();
    *notion.page_delay.lock().unwrap() = READ_BUDGET / 2 + Duration::from_secs(1);
    assert!(service.run_due().await.unwrap());
    let checkpoint = r#"{"page":"2"}"#.to_string();

    notion
        .failing_cursors
        .lock()
        .unwrap()
        .insert("2".to_string());
    assert!(service.run_due().await.unwrap());
    assert_eq!(
        status(&repository),
        SyncStatus::Failed {
            failure: SyncFailure::SourceUnavailable
        }
    );

    notion.failing_cursors.lock().unwrap().clear();
    assert!(service.run_due().await.unwrap());
    assert_eq!(
        *repository.claimed_cursors.lock().unwrap(),
        vec![None, Some(checkpoint.clone()), Some(checkpoint)]
    );
    assert_eq!(titles(&tables, &sync), vec!["One", "Three", "Two"]);
    assert_eq!(status(&repository), SyncStatus::Synced);
}

#[tokio::test(start_paused = true)]
async fn a_scan_spread_over_runs_deletes_the_rows_gone_from_the_source() {
    let (service, repository, tables, notion) = paged(Some(1));
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title_property()]));
    notion.rows.lock().unwrap().extend([
        notion_page(TASK_ONE, "One", "Doing", TASK_TWO),
        notion_page(TASK_TWO, "Two", "Doing", TASK_TWO),
        notion_page(THREE, "Three", "Doing", TASK_TWO),
        notion_page(FOUR, "Four", "Doing", TASK_TWO),
    ]);
    let sync = service
        .create_sync(alice_edits(DATABASE), notion_sync())
        .await
        .unwrap();
    // Every run reads two pages: every scan takes two runs.
    *notion.page_delay.lock().unwrap() = READ_BUDGET / 2 + Duration::from_secs(1);
    assert!(service.run_due().await.unwrap());
    assert!(service.run_due().await.unwrap());
    assert_eq!(titles(&tables, &sync), vec!["Four", "One", "Three", "Two"]);
    assert_eq!(status(&repository), SyncStatus::Synced);

    // The first row goes; the next scan reads it nowhere.
    notion.rows.lock().unwrap().remove(0);
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());
    assert_eq!(
        titles(&tables, &sync),
        vec!["Four", "One", "Three", "Two"],
        "the first part of a scan deletes nothing"
    );
    assert!(service.run_due().await.unwrap());
    assert_eq!(titles(&tables, &sync), vec!["Four", "Three", "Two"]);
    assert_eq!(status(&repository), SyncStatus::Synced);
}

#[tokio::test(start_paused = true)]
async fn a_row_notion_loses_while_its_references_are_read_is_unread_and_the_rest_are_written() {
    let (service, repository, tables, notion) = paged(None);
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title_property()]));
    notion.rows.lock().unwrap().extend([
        notion_page(TASK_ONE, "One", "Doing", TASK_TWO),
        notion_page(TASK_TWO, "Two", "Doing", TASK_TWO),
    ]);
    let sync = service
        .create_sync(alice_edits(DATABASE), notion_sync())
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());

    let one = NotionId::parse(TASK_ONE).unwrap();
    notion
        .cut_relations
        .lock()
        .unwrap()
        .insert(one.clone(), vec![one.clone()]);
    notion.gone_rows.lock().unwrap().insert(one);
    notion.rows.lock().unwrap()[1].title = "Two, edited".to_string();
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());

    assert_eq!(titles(&tables, &sync), vec!["One", "Two, edited"]);
    assert_eq!(
        status(&repository),
        SyncStatus::Partial {
            skipped_rows: 0,
            read_complete: false
        }
    );
}

#[tokio::test]
async fn the_user_directory_is_read_only_when_a_column_names_people() {
    let (service, _, _, notion) = paged(None);
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title_property()]));
    notion
        .rows
        .lock()
        .unwrap()
        .push(notion_page(TASK_ONE, "One", "Doing", BOB_NOTION));
    service
        .create_sync(alice_edits(DATABASE), notion_sync())
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());
    assert_eq!(*notion.directory_reads.lock().unwrap(), 0);
}

/// A Notion table with a title and the people property `kind` named
/// "Owner", synced once while the directory lists Bob: the owner cell names
/// him.
async fn owned_by_bob(
    kind: NotionPropertyKind,
) -> (
    Service,
    FakeRepo,
    FakeTables,
    FakeNotion,
    DatabaseSync,
    CellWrite,
) {
    let (service, repository, tables, notion) = paged(None);
    *notion.source.lock().unwrap() = Some(tasks_source(vec![
        title_property(),
        NotionPropertySchema {
            id: "ow".to_string(),
            name: "Owner".to_string(),
            kind,
        },
    ]));
    notion
        .rows
        .lock()
        .unwrap()
        .push(notion_page(TASK_ONE, "Write the plan", "Doing", BOB_NOTION));
    notion.users.lock().unwrap().extend([
        NotionUser {
            id: NotionId::parse(BOB_NOTION).unwrap(),
            name: Some("Bob".to_string()),
            email: Some("bob@example.com".to_string()),
        },
        NotionUser {
            id: NotionId::parse(NO_EMAIL_NOTION).unwrap(),
            name: Some("Someone".to_string()),
            email: None,
        },
    ]);
    let sync = service
        .create_sync(alice_edits(DATABASE), notion_sync())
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
    (service, repository, tables, notion, sync, owner)
}

fn owner_is(notion: &FakeNotion, owner: &str) {
    notion.rows.lock().unwrap()[0].properties.insert(
        "Owner".to_string(),
        NotionValue::People(vec![NotionId::parse(owner).unwrap()]),
    );
}

#[tokio::test]
async fn a_person_the_directory_cannot_place_leaves_the_cell_as_it_is() {
    for unplaced in [GUEST_NOTION, NO_EMAIL_NOTION] {
        let (service, _, tables, notion, sync, owner) =
            owned_by_bob(NotionPropertyKind::People).await;

        owner_is(&notion, unplaced);
        service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
        assert!(service.run_due().await.unwrap());

        let cells = tables
            .table_rows(sync.table_id)
            .into_values()
            .next()
            .unwrap();
        assert!(cells.contains(&owner), "{unplaced}: {cells:?}");
    }
}

#[tokio::test]
async fn who_created_or_last_edited_a_row_stays_while_the_directory_is_unreadable() {
    for kind in [
        NotionPropertyKind::CreatedBy,
        NotionPropertyKind::LastEditedBy,
    ] {
        let (service, _, tables, notion, sync, owner) = owned_by_bob(kind.clone()).await;

        *notion.users_forbidden.lock().unwrap() = true;
        service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
        assert!(service.run_due().await.unwrap());

        let cells = tables
            .table_rows(sync.table_id)
            .into_values()
            .next()
            .unwrap();
        assert!(cells.contains(&owner), "{kind:?}: {cells:?}");
    }
}

#[tokio::test]
async fn a_later_read_of_an_older_notion_row_changes_nothing() {
    let (service, _, tables, notion) = paged(None);
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title_property()]));
    let mut newer = notion_page(TASK_ONE, "Plan, v2", "Doing", TASK_TWO);
    newer.last_edited = Utc.with_ymd_and_hms(2026, 11, 2, 0, 0, 0).unwrap();
    notion.rows.lock().unwrap().push(newer);
    let sync = service
        .create_sync(alice_edits(DATABASE), notion_sync())
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());

    // A lagging replica answers with the row as it was before.
    *notion.rows.lock().unwrap() = vec![notion_page(TASK_ONE, "Plan, v1", "Doing", TASK_TWO)];
    service.sync_now(alice_edits(DATABASE), SYNC).await.unwrap();
    assert!(service.run_due().await.unwrap());

    assert_eq!(titles(&tables, &sync), vec!["Plan, v2"]);
}

#[tokio::test]
async fn a_row_listed_twice_in_one_read_is_written_at_its_newest_edit() {
    let (service, _, tables, notion) = paged(Some(1));
    *notion.source.lock().unwrap() = Some(tasks_source(vec![title_property()]));
    let mut newer = notion_page(TASK_ONE, "Plan, v2", "Doing", TASK_TWO);
    newer.last_edited = Utc.with_ymd_and_hms(2026, 11, 2, 0, 0, 0).unwrap();
    // Listed newest last, as a query restarted past Notion's cap may.
    notion
        .rows
        .lock()
        .unwrap()
        .extend([notion_page(TASK_ONE, "Plan, v1", "Doing", TASK_TWO), newer]);
    let sync = service
        .create_sync(alice_edits(DATABASE), notion_sync())
        .await
        .unwrap();
    assert!(service.run_due().await.unwrap());

    assert_eq!(titles(&tables, &sync), vec!["Plan, v2"]);
}
