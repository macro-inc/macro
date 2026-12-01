//! Synced databases made under a claim: retried, raced, and finished by the
//! worker when their request stopped.

use super::fakes::Hook;
use super::*;

fn notion_create() -> NewSync {
    NewSync {
        id: SYNC,
        source: SyncSource::NotionDataSource {
            data_source_id: NotionId::parse(NOTION_SOURCE).unwrap(),
        },
    }
}

/// A service whose Notion source Alice may make a synced database from.
fn creating() -> (Service, FakeRepo, FakeTables, FakeNotion) {
    let (service, repository, tables, access, _, notion) = service();
    *notion.source.lock().unwrap() = Some(tasks_source(vec![NotionPropertySchema {
        id: "title".to_string(),
        name: "Name".to_string(),
        kind: NotionPropertyKind::Title,
    }]));
    access
        .editors
        .lock()
        .unwrap()
        .push((ALICE.to_string(), synced_database_id(SYNC)));
    (service, repository, tables, notion)
}

fn table_ids(tables: &FakeTables, database: DatabaseId) -> Vec<TableId> {
    tables.databases.lock().unwrap()[&database]
        .iter()
        .map(|table| table.id)
        .collect()
}

#[tokio::test]
async fn a_synced_create_that_stopped_before_its_database_existed_makes_it_once_on_retry() {
    let (service, repository, tables, _) = creating();

    *tables.fail_next_create.lock().unwrap() = true;
    assert!(
        service
            .create_synced_database(&alice(), notion_create())
            .await
            .is_err()
    );
    let sync = service
        .create_synced_database(&alice(), notion_create())
        .await
        .unwrap();

    assert_eq!(sync.database_id, synced_database_id(SYNC));
    assert_eq!(tables.created_databases.lock().unwrap().len(), 1);
    assert_eq!(table_ids(&tables, sync.database_id), vec![sync.table_id]);
    assert!(repository.claims.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_synced_create_that_stopped_after_making_its_database_reuses_it() {
    let (service, repository, tables, _) = creating();

    *tables.fail_next_apply.lock().unwrap() = true;
    assert!(
        service
            .create_synced_database(&alice(), notion_create())
            .await
            .is_err()
    );
    let sync = service
        .create_synced_database(&alice(), notion_create())
        .await
        .unwrap();

    assert_eq!(sync.database_id, synced_database_id(SYNC));
    assert_eq!(tables.created_databases.lock().unwrap().len(), 1);
    assert_eq!(table_ids(&tables, sync.database_id), vec![sync.table_id]);
    assert!(repository.claims.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_attempt_delayed_past_a_parallel_one_that_finished_keeps_that_database_and_sync() {
    let (service, repository, tables, _) = creating();
    // While this attempt is on its way to make the database, a parallel
    // request makes it, adds the synced table, stores the sync, drops the
    // claim and answers.
    let database = synced_database_id(SYNC);
    let table = crate::domain::source::table_id(SYNC);
    let parallel = {
        let repository = repository.clone();
        let tables = tables.clone();
        Hook(Box::new(move || {
            tables.databases.lock().unwrap().insert(
                database,
                vec![SyncTable {
                    id: table,
                    name: "Tasks".to_string(),
                    columns: vec![],
                }],
            );
            tables.created_databases.lock().unwrap().push((
                ALICE.to_string(),
                database,
                "Tasks".to_string(),
            ));
            *repository.racing_sync.lock().unwrap() = Some(NewSyncRecord {
                id: SYNC,
                database_id: database,
                table_id: table,
                created_by: alice(),
                source: notion_create().source,
                columns: vec![],
            });
            repository.claims.lock().unwrap().remove(&SYNC);
        }))
    };
    *tables.before_create.lock().unwrap() = Some(parallel);

    let sync = service
        .create_synced_database(&alice(), notion_create())
        .await
        .unwrap();

    assert_eq!(sync.database_id, database);
    assert_eq!(sync.table_id, table);
    assert_eq!(tables.created_databases.lock().unwrap().len(), 1);
    assert_eq!(table_ids(&tables, database), vec![table]);
    assert_eq!(repository.syncs.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_worker_finishes_a_create_whose_request_stopped() {
    let (service, repository, tables, _) = creating();
    *tables.fail_next_create.lock().unwrap() = true;
    assert!(
        service
            .create_synced_database(&alice(), notion_create())
            .await
            .is_err()
    );

    repository.abandoned.lock().unwrap().push(SYNC);
    assert!(service.run_due().await.unwrap());

    let sync = repository.syncs.lock().unwrap()[0].clone();
    assert_eq!(sync.id, SYNC);
    assert_eq!(sync.database_id, synced_database_id(SYNC));
    assert_eq!(table_ids(&tables, sync.database_id), vec![sync.table_id]);
    assert!(repository.claims.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_worker_drops_a_stopped_create_whose_source_is_gone() {
    let (service, repository, tables, notion) = creating();
    *tables.fail_next_create.lock().unwrap() = true;
    assert!(
        service
            .create_synced_database(&alice(), notion_create())
            .await
            .is_err()
    );
    *notion.source.lock().unwrap() = None;

    repository.abandoned.lock().unwrap().push(SYNC);
    assert!(service.run_due().await.unwrap());

    assert!(repository.syncs.lock().unwrap().is_empty());
    assert!(repository.claims.lock().unwrap().is_empty());
}
