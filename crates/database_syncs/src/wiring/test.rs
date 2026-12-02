//! The service as hosts build it, over the real databases service, entity
//! access and teams in Postgres: a Granola meeting becomes a row its owner
//! reads, follows the meeting's changes, and goes when the meeting does.

use std::sync::Mutex;

use async_trait::async_trait;
use call::domain::imports::{ImportedCall, ImportedCallPreview, ImportedCallRecord};
use call::domain::records::{CallEntityRecord, CallProvider, ExternalCallId};
use chrono::{TimeZone, Utc};
use databases::domain::models::TableId;
use databases::domain::ports::{DatabaseRowReads, DatabasesService};
use entity_access::domain::models::{EntityAccessReceipt, EntityType, ViewAccessLevel};
use entity_access::domain::service::EntityAccessServiceImpl;
use entity_access::outbound::PgAccessRepository;
use import_notion::domain::model::{
    NotionDataSource, NotionId, NotionPage, NotionUser, PageMarkdown, Paged, RowsPage, SearchHit,
    SearchObject,
};
use import_notion::domain::ports::{NotionApi, NotionError};
use import_notion::domain::views::{NotionView, ViewScope};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker::domain::service::NoopMacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{CellValue, CellWrite, DatabaseId};
use teams::outbound::team_repo::TeamRepositoryImpl;
use uuid::Uuid;

use super::*;
use crate::domain::models::{
    DatabaseSyncError, GranolaField, NewSync, SyncField, SyncSource, SyncStatus,
};
use crate::domain::ports::{DatabaseSyncsRepo, DatabaseSyncsService, SyncTables};

/// Table events no one listens to.
struct Unheard;

impl databases::domain::ports::TableEventPublisher for Unheard {
    type Error = std::convert::Infallible;

    async fn database_changed(&self, _: DatabaseId) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn table_changed(
        &self,
        _: DatabaseId,
        _: TableId,
        _: databases::domain::models::TableVersion,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn awareness(
        &self,
        _: DatabaseId,
        _: &MacroUserIdStr<'_>,
        _: bool,
        _: &databases::domain::models::Awareness,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// The owner's imported Granola meetings.
struct Meetings(Mutex<Vec<ImportedCallRecord>>);

#[async_trait]
impl CallImportService for Meetings {
    async fn ingest(&self, _: ImportedCall) -> Result<Uuid, rootcause::Report> {
        unimplemented!("syncs only read meetings")
    }

    async fn list(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ImportedCallPreview>, rootcause::Report> {
        unimplemented!("syncs read source records")
    }

    async fn list_source_records(
        &self,
        _: &MacroUserIdStr<'static>,
        provider: CallProvider,
    ) -> Result<Vec<ImportedCallRecord>, rootcause::Report> {
        assert_eq!(provider, CallProvider::Granola);
        Ok(self.0.lock().unwrap().clone())
    }

    async fn read(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<Option<CallEntityRecord>, rootcause::Report> {
        unimplemented!("syncs read source records")
    }
}

/// Every user's Granola is connected.
struct Connected;

#[async_trait]
impl Accounts for Connected {
    async fn connected(&self, _: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        Ok(true)
    }

    async fn holders(&self) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
        unimplemented!("syncs ask about one user")
    }
}

/// No one has connected Notion.
struct NoNotion;

impl NotionApi for NoNotion {
    async fn search(
        &self,
        _: SearchObject,
        _: Option<String>,
    ) -> Result<Paged<SearchHit>, NotionError> {
        unimplemented!("never connected")
    }

    async fn page(&self, _: &NotionId) -> Result<NotionPage, NotionError> {
        unimplemented!("never connected")
    }

    async fn page_markdown(&self, _: &NotionId) -> Result<PageMarkdown, NotionError> {
        unimplemented!("never connected")
    }

    async fn data_source(&self, _: &NotionId) -> Result<NotionDataSource, NotionError> {
        unimplemented!("never connected")
    }

    async fn database_sources(&self, _: &NotionId) -> Result<Vec<NotionId>, NotionError> {
        unimplemented!("never connected")
    }

    async fn list_views(
        &self,
        _: &ViewScope,
        _: Option<String>,
    ) -> Result<Paged<NotionId>, NotionError> {
        unimplemented!("never connected")
    }

    async fn retrieve_view(&self, _: &NotionId) -> Result<NotionView, NotionError> {
        unimplemented!("never connected")
    }

    async fn query_data_source(
        &self,
        _: &NotionId,
        _: Option<String>,
    ) -> Result<RowsPage, NotionError> {
        unimplemented!("never connected")
    }

    async fn users(&self, _: Option<String>) -> Result<Paged<NotionUser>, NotionError> {
        unimplemented!("never connected")
    }
}

impl NotionConnections for NoNotion {
    type Api = NoNotion;

    async fn for_user(&self, _: &MacroUserIdStr<'static>) -> Result<Option<NoNotion>, NotionError> {
        Ok(None)
    }
}

/// A user id no other test in this process shares: entity access caches
/// answers process-wide.
fn unique_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|syncs-{}@example.com", Uuid::new_v4())).unwrap()
}

async fn insert_user(pool: &PgPool, user_id: &str) {
    let macro_user_id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)"#,
        macro_user_id,
        user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        user_id,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_granola_meeting_becomes_a_row_that_follows_it(pool: PgPool) {
    let owner = unique_user();
    insert_user(&pool, owner.as_ref()).await;
    let entity_access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let databases = Arc::new(databases::wiring::build_service(
        pool.clone(),
        entity_access.clone(),
        Unheard,
        NoopMacroEventBroker,
    ));
    let call_id = Uuid::now_v7();
    let meetings = Arc::new(Meetings(Mutex::new(vec![ImportedCallRecord {
        id: call_id,
        title: Some("Kickoff".to_string()),
        started_at: Some(Utc.with_ymd_and_hms(2026, 11, 2, 15, 0, 0).unwrap()),
        ended_at: None,
        attendees: vec!["Alice".to_string()],
        external_id: ExternalCallId("note_kickoff".to_string()),
        external_url: Some("https://notes.granola.ai/d/kickoff".to_string()),
        summary: None,
        external_updated_at: None,
    }])));
    let syncs = build_service(
        pool.clone(),
        databases.clone(),
        entity_access,
        SyncSources {
            calls: meetings.clone(),
            granola_accounts: Arc::new(Connected),
            notion: NoNotion,
            teams: Arc::new(TeamRepositoryImpl::new(pool.clone())),
        },
    );

    // A synced table in a new database: the client makes the database, then
    // syncs a table into it.
    let database = databases
        .create_database(databases::domain::models::CreateDatabase {
            name: "Meetings".to_string(),
            owner_id: owner.clone(),
            acting_bot: None,
            first_table: None,
        })
        .await
        .unwrap();
    let sync = syncs
        .create_sync(
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                owner.clone(),
                &database.id.to_string(),
                EntityType::Database,
            ),
            NewSync {
                id: Uuid::now_v7(),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();
    assert!(syncs.run_due().await.unwrap());

    let view = || {
        EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
            &sync.database_id.to_string(),
            EntityType::Database,
        )
    };
    let detail = databases.get_database(view()).await.unwrap();
    assert!(
        detail
            .tables
            .iter()
            .any(|table| table.table.id == sync.table_id && table.table.name == "Granola meetings")
    );
    let title = sync
        .columns
        .iter()
        .find(|column| {
            column.field
                == SyncField::Granola {
                    field: GranolaField::Title,
                }
        })
        .unwrap()
        .column;
    let rows = databases
        .column_cells(view(), sync.table_id, title)
        .await
        .unwrap();
    assert_eq!(
        rows.values().cloned().collect::<Vec<_>>(),
        vec![CellValue::Text("Kickoff".to_string())]
    );
    let row = *rows.keys().next().unwrap();

    meetings.0.lock().unwrap()[0].title = Some("Kickoff, renamed".to_string());
    syncs
        .sync_now(
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                owner.clone(),
                &sync.database_id.to_string(),
                EntityType::Database,
            ),
            sync.id,
        )
        .await
        .unwrap();
    assert!(syncs.run_due().await.unwrap());
    let cells = databases
        .cells_of_rows(view(), sync.table_id, &[row])
        .await
        .unwrap();
    assert!(cells[&row].contains(&CellWrite {
        column: title,
        value: CellValue::Text("Kickoff, renamed".to_string()),
    }));

    meetings.0.lock().unwrap().clear();
    syncs
        .source_changed(&owner, crate::domain::models::SourceKind::GranolaMeetings)
        .await
        .unwrap();
    assert!(syncs.run_due().await.unwrap());
    assert_eq!(databases.row_count(view(), sync.table_id).await.unwrap(), 0);
    assert_eq!(
        syncs
            .list_syncs(EntityAccessReceipt::dangerously_assert_authenticated_user(
                owner.clone(),
                &sync.database_id.to_string(),
                EntityType::Database,
            ))
            .await
            .unwrap()[0]
            .status,
        SyncStatus::Synced
    );
}

type Access = EntityAccessServiceImpl<PgAccessRepository>;
type Databases = databases::wiring::PgDatabasesService<Unheard, NoopMacroEventBroker, Access>;
type Syncs = PgDatabaseSyncsService<Databases, Access, NoNotion, TeamRepositoryImpl>;

/// A Granola sync of `meetings` into a new database of a new owner's, as
/// hosts build it.
async fn granola_sync(
    pool: &PgPool,
    meetings: Vec<ImportedCallRecord>,
) -> (Syncs, Arc<Databases>, crate::domain::models::DatabaseSync) {
    let owner = unique_user();
    insert_user(pool, owner.as_ref()).await;
    let entity_access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let databases = Arc::new(databases::wiring::build_service(
        pool.clone(),
        entity_access.clone(),
        Unheard,
        NoopMacroEventBroker,
    ));
    let syncs = build_service(
        pool.clone(),
        databases.clone(),
        entity_access,
        SyncSources {
            calls: Arc::new(Meetings(Mutex::new(meetings))),
            granola_accounts: Arc::new(Connected),
            notion: NoNotion,
            teams: Arc::new(TeamRepositoryImpl::new(pool.clone())),
        },
    );
    let database = databases
        .create_database(databases::domain::models::CreateDatabase {
            name: "Meetings".to_string(),
            owner_id: owner.clone(),
            acting_bot: None,
            first_table: None,
        })
        .await
        .unwrap();
    let sync = syncs
        .create_sync(
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                owner,
                &database.id.to_string(),
                EntityType::Database,
            ),
            NewSync {
                id: Uuid::now_v7(),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();
    (syncs, databases, sync)
}

fn meeting(title: &str, url: &str) -> ImportedCallRecord {
    ImportedCallRecord {
        id: Uuid::now_v7(),
        title: Some(title.to_string()),
        started_at: None,
        ended_at: None,
        attendees: vec![],
        external_id: ExternalCallId(format!("note_{title}")),
        external_url: Some(url.to_string()),
        summary: None,
        external_updated_at: None,
    }
}

fn link_column(sync: &crate::domain::models::DatabaseSync) -> models_databases::ColumnId {
    sync.columns
        .iter()
        .find(|column| {
            column.field
                == SyncField::Granola {
                    field: GranolaField::Link,
                }
        })
        .unwrap()
        .column
}

/// Everything logged, spans included, while the returned guard lives.
fn captured_logs() -> (Arc<Mutex<Vec<u8>>>, tracing::subscriber::DefaultGuard) {
    #[derive(Clone)]
    struct Sink(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let logs = Arc::new(Mutex::new(Vec::new()));
    let sink = Sink(logs.clone());
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_span_events(tracing_subscriber::fmt::format::FmtSpan::FULL)
        .with_writer(move || sink.clone())
        .finish();
    let guard = tracing::subscriber::set_default(subscriber);
    // Callsites another test already met under no subscriber would stay
    // silent here otherwise.
    tracing::callsite::rebuild_interest_cache();
    (logs, guard)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_malformed_source_link_never_reaches_the_logs(pool: PgPool) {
    const SENTINEL: &str = "sentinel-7f3a91";
    let (logs, _guard) = captured_logs();
    let malformed = format!("https://[{SENTINEL}/notes");
    let (syncs, databases, sync) = granola_sync(&pool, vec![meeting("Kickoff", &malformed)]).await;

    // The mapper keeps the link out of the row. Run twice: a callsite first
    // met by another test, under no subscriber, is registered by the first
    // run and heard from in the second.
    assert!(syncs.run_due().await.unwrap());
    tracing::callsite::rebuild_interest_cache();
    syncs
        .sync_now(
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                sync.created_by.clone(),
                &sync.database_id.to_string(),
                EntityType::Database,
            ),
            sync.id,
        )
        .await
        .unwrap();
    assert!(syncs.run_due().await.unwrap());
    // And a write that does carry it, refused by the table, is not logged
    // with it.
    let refused = databases
        .apply_sync_ops(
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                sync.created_by.clone(),
                &sync.database_id.to_string(),
                EntityType::Database,
            ),
            databases::domain::models::Viewer {
                user_id: sync.created_by.clone(),
                acting_bot: None,
            },
            databases::domain::models::OpBatch::from(vec![models_databases::DatabaseOp::Rows {
                table: sync.table_id,
                change: models_databases::RowsChange::Insert {
                    rows: vec![vec![CellWrite {
                        column: link_column(&sync),
                        value: CellValue::Link(vec![malformed.clone()]),
                    }]],
                    ids: None,
                },
            }]),
            None,
        )
        .await;

    assert!(
        matches!(
            refused,
            Err(databases::domain::models::DatabaseError::InvalidOp(_))
        ),
        "{refused:?}"
    );
    let logged = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert!(
        logged.contains("database_sync.run"),
        "logs were captured: {logged}"
    );
    assert!(!logged.contains(SENTINEL), "{logged}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sync_delete_waits_for_a_write_still_committing_and_nothing_lands_after(pool: PgPool) {
    let (_, databases, sync) = granola_sync(&pool, vec![]).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let lease = repository
        .claim_due(std::time::Duration::from_secs(600))
        .await
        .unwrap()
        .unwrap()
        .lease;
    let tables = DatabasesServiceTables::new(databases.clone());
    let write = |title: &'static str| {
        let tables = tables.clone();
        let sync = sync.clone();
        let row = models_databases::RowId::from_uuid(Uuid::now_v7());
        async move {
            let written = [crate::domain::ports::WrittenRow {
                external_id: format!("note_{title}"),
                row_id: row,
                fingerprint: [1; 32],
                revision: None,
            }];
            tables
                .apply_fenced(
                    EntityAccessReceipt::dangerously_assert_authenticated_user(
                        sync.created_by.clone(),
                        &sync.database_id.to_string(),
                        EntityType::Database,
                    ),
                    databases::domain::models::Viewer {
                        user_id: sync.created_by.clone(),
                        acting_bot: None,
                    },
                    vec![models_databases::DatabaseOp::Rows {
                        table: sync.table_id,
                        change: models_databases::RowsChange::Insert {
                            rows: vec![vec![CellWrite {
                                column: sync.columns[0].column,
                                value: CellValue::Text(title.to_string()),
                            }]],
                            ids: Some(vec![row]),
                        },
                    }],
                    crate::domain::ports::SyncFence {
                        sync_id: sync.id,
                        lease,
                        written: &written,
                    },
                )
                .await
        }
    };
    // Hold every write's commit at a deferred check until the test lets go.
    sqlx::raw_sql(
        r#"
        CREATE FUNCTION hold_commit() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            PERFORM pg_advisory_lock_shared(4242);
            RETURN NULL;
        END;
        $$;
        CREATE CONSTRAINT TRIGGER hold_commit AFTER UPDATE ON database_tables
            DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION hold_commit();
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut holder = pool.acquire().await.unwrap();
    sqlx::raw_sql("SELECT pg_advisory_lock(4242)")
        .execute(&mut *holder)
        .await
        .unwrap();

    // The run's write reaches its commit and waits there; the owner
    // deletes the sync meanwhile, and the run is cancelled.
    let writing = tokio::spawn(write("Kickoff"));
    // Time for the write to take the sync's row and reach its commit.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let mut deleting = {
        let repository = repository.clone();
        let sync = sync.clone();
        tokio::spawn(async move {
            repository
                .delete_sync(sync.database_id, sync.id)
                .await
                .unwrap()
        })
    };
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), &mut deleting)
            .await
            .is_err(),
        "the delete waits for the write"
    );
    writing.abort();
    sqlx::raw_sql("SELECT pg_advisory_unlock(4242)")
        .execute(&mut *holder)
        .await
        .unwrap();
    assert!(deleting.await.unwrap());

    // Whatever the cancelled write did happened before the delete; a write
    // after it is refused and leaves nothing.
    let view = EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
        &sync.database_id.to_string(),
        EntityType::Database,
    );
    let before = databases
        .row_count(view.clone(), sync.table_id)
        .await
        .unwrap();
    let late = write("Late").await;
    assert!(
        matches!(
            late,
            Err(databases::domain::models::DatabaseError::SyncLeaseLost)
        ),
        "{late:?}"
    );
    assert_eq!(
        databases.row_count(view, sync.table_id).await.unwrap(),
        before
    );
}

/// Said when a held write is reached, then awaited for its release.
type HeldWrite = (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>);

/// The databases service's tables, with the next table write held once it
/// has committed, as a create cut off between its two commits would be.
#[derive(Clone)]
struct CutOff<Tables> {
    tables: Tables,
    /// Said once the held write has committed; the write then waits for the
    /// release.
    held: Arc<Mutex<Option<HeldWrite>>>,
    /// Said when the next read of a database begins, before it reads; the
    /// read then waits for the release, as a paused request would.
    paused_read: Arc<Mutex<Option<HeldWrite>>>,
}

impl<Tables: SyncTables + Clone> SyncTables for CutOff<Tables> {
    async fn database(
        &self,
        database_id: DatabaseId,
    ) -> Result<Option<crate::domain::ports::SyncDatabase>, databases::domain::models::DatabaseError>
    {
        let paused = self.paused_read.lock().unwrap().take();
        if let Some((reached, release)) = paused {
            reached.notify_one();
            release.notified().await;
        }
        self.tables.database(database_id).await
    }

    async fn existing_rows(
        &self,
        database_id: DatabaseId,
        table_id: TableId,
        rows: &[models_databases::RowId],
    ) -> Result<
        std::collections::HashSet<models_databases::RowId>,
        databases::domain::models::DatabaseError,
    > {
        self.tables.existing_rows(database_id, table_id, rows).await
    }

    async fn apply_claimed(
        &self,
        receipt: EntityAccessReceipt<entity_access::domain::models::EditAccessLevel>,
        viewer: databases::domain::models::Viewer,
        ops: Vec<models_databases::DatabaseOp>,
        claim: crate::domain::models::SyncId,
    ) -> Result<Vec<models_databases::OpResult>, databases::domain::models::DatabaseError> {
        let applied = self.tables.apply_claimed(receipt, viewer, ops, claim).await;
        let held = self.held.lock().unwrap().take();
        if let Some((reached, release)) = held {
            reached.notify_one();
            release.notified().await;
        }
        applied
    }

    async fn apply_fenced(
        &self,
        receipt: EntityAccessReceipt<entity_access::domain::models::EditAccessLevel>,
        viewer: databases::domain::models::Viewer,
        ops: Vec<models_databases::DatabaseOp>,
        fence: crate::domain::ports::SyncFence<'_>,
    ) -> Result<Vec<models_databases::OpResult>, databases::domain::models::DatabaseError> {
        self.tables.apply_fenced(receipt, viewer, ops, fence).await
    }
}

type CutOffSyncs = crate::domain::service::DatabaseSyncsServiceImpl<
    PgSyncsRepo,
    CutOff<DatabasesServiceTables<Databases>>,
    EntityAccessCreators<Access>,
    ImportedGranolaMeetings,
    NoNotion,
    TeamRoster<Access, TeamRepositoryImpl>,
>;

/// The service as hosts build it, everything on `pool` as in the harness,
/// with table writes that can be cut off; and a new owner's new database.
async fn cut_off_syncs(
    pool: &PgPool,
) -> (
    Arc<CutOffSyncs>,
    CutOff<DatabasesServiceTables<Databases>>,
    Arc<Databases>,
    MacroUserIdStr<'static>,
    DatabaseId,
) {
    let owner = unique_user();
    insert_user(pool, owner.as_ref()).await;
    let entity_access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let databases = Arc::new(databases::wiring::build_service(
        pool.clone(),
        entity_access.clone(),
        Unheard,
        NoopMacroEventBroker,
    ));
    let tables = CutOff {
        tables: DatabasesServiceTables::new(databases.clone()),
        held: Arc::default(),
        paused_read: Arc::default(),
    };
    let syncs = Arc::new(crate::domain::service::DatabaseSyncsServiceImpl::new(
        PgSyncsRepo::new(pool.clone()),
        tables.clone(),
        EntityAccessCreators::new(entity_access.clone()),
        ImportedGranolaMeetings::new(Arc::new(Meetings(Mutex::new(vec![]))), Arc::new(Connected)),
        NoNotion,
        TeamRoster::new(
            entity_access,
            Arc::new(TeamRepositoryImpl::new(pool.clone())),
        ),
    ));
    let database = databases
        .create_database(databases::domain::models::CreateDatabase {
            name: "Meetings".to_string(),
            owner_id: owner.clone(),
            acting_bot: None,
            first_table: None,
        })
        .await
        .unwrap();
    (syncs, tables, databases, owner, database.id)
}

fn edits(
    owner: &MacroUserIdStr<'static>,
    database: DatabaseId,
) -> EntityAccessReceipt<entity_access::domain::models::EditAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        owner.clone(),
        &database.to_string(),
        EntityType::Database,
    )
}

async fn table_count(databases: &Databases, database: DatabaseId) -> usize {
    databases
        .get_database(
            EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
                &database.to_string(),
                EntityType::Database,
            ),
        )
        .await
        .unwrap()
        .tables
        .len()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_create_cut_off_after_its_table_commits_is_finished_by_the_next_create(pool: PgPool) {
    let (syncs, tables, databases, owner, database) = cut_off_syncs(&pool).await;
    let before = table_count(&databases, database).await;
    let reached = Arc::new(tokio::sync::Notify::new());
    *tables.held.lock().unwrap() = Some((reached.clone(), Arc::default()));
    let first = Uuid::now_v7();

    // The first create commits its table, then is cancelled before it
    // stores its sync.
    let cut_off = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id: first,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    });
    reached.notified().await;
    cut_off.abort();
    assert!(cut_off.await.unwrap_err().is_cancelled());
    assert_eq!(table_count(&databases, database).await, before + 1);

    // A create under another id, from a fresh session, finishes it.
    let next = syncs
        .create_sync(
            edits(&owner, database),
            NewSync {
                id: Uuid::now_v7(),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();

    assert_eq!(next.id, first);
    assert_eq!(next.table_id, crate::domain::source::table_id(first));
    assert_eq!(table_count(&databases, database).await, before + 1);
    assert_eq!(
        syncs
            .list_syncs(edits(&owner, database))
            .await
            .unwrap()
            .len(),
        1
    );
    // The cut-off create's own retry answers the same sync.
    let retried = syncs
        .create_sync(
            edits(&owner, database),
            NewSync {
                id: first,
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();
    assert_eq!(retried, next);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_burst_of_creates_on_a_small_shared_pool_makes_one_table(pool: PgPool) {
    // Two connections for everything, as a busy harness's pool might have
    // free; a create that held one while waiting for another would starve.
    let small = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(std::time::Duration::from_secs(10))
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let (syncs, _, databases, owner, database) = cut_off_syncs(&small).await;
    let before = table_count(&databases, database).await;

    let creates: Vec<_> = (0..8)
        .map(|_| {
            let syncs = syncs.clone();
            let receipt = edits(&owner, database);
            tokio::spawn(async move {
                syncs
                    .create_sync(
                        receipt,
                        NewSync {
                            id: Uuid::now_v7(),
                            source: SyncSource::GranolaMeetings,
                        },
                    )
                    .await
            })
        })
        .collect();
    let mut answered = std::collections::HashSet::new();
    for create in creates {
        answered.insert(create.await.unwrap().unwrap().id);
    }

    assert_eq!(answered.len(), 1);
    assert_eq!(table_count(&databases, database).await, before + 1);
    assert_eq!(
        syncs
            .list_syncs(edits(&owner, database))
            .await
            .unwrap()
            .len(),
        1
    );
}

async fn claim_rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM database_sync_claims"#)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_completer_paused_until_its_table_was_deleted_writes_nothing(pool: PgPool) {
    let (syncs, tables, databases, owner, database) = cut_off_syncs(&pool).await;
    let before = table_count(&databases, database).await;
    let reached = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    *tables.paused_read.lock().unwrap() = Some((reached.clone(), release.clone()));
    let proposed = Uuid::now_v7();

    // This create has its claim, then pauses before it reads the database.
    let paused = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id: proposed,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    });
    reached.notified().await;
    // Another create finishes the claim, and the owner deletes the table.
    let finished = syncs
        .create_sync(
            edits(&owner, database),
            NewSync {
                id: Uuid::now_v7(),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap();
    assert_eq!(finished.id, proposed);
    databases
        .apply_ops(
            edits(&owner, database),
            databases::domain::models::Viewer {
                user_id: owner.clone(),
                acting_bot: None,
            },
            databases::domain::models::OpBatch::from(vec![models_databases::DatabaseOp::Table {
                table: finished.table_id,
                change: models_databases::TableChange::Delete,
            }]),
        )
        .await
        .unwrap();
    assert_eq!(table_count(&databases, database).await, before);

    release.notify_one();
    let resumed = paused.await.unwrap();

    assert!(
        matches!(resumed, Err(DatabaseSyncError::ClaimEnded)),
        "{resumed:?}"
    );
    assert_eq!(table_count(&databases, database).await, before);
    assert!(
        syncs
            .list_syncs(edits(&owner, database))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(claim_rows(&pool).await, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_databases_creating_under_one_id_leave_one_sync_and_no_claim(pool: PgPool) {
    let (syncs, _, databases, owner, first) = cut_off_syncs(&pool).await;
    let second = databases
        .create_database(databases::domain::models::CreateDatabase {
            name: "More meetings".to_string(),
            owner_id: owner.clone(),
            acting_bot: None,
            first_table: None,
        })
        .await
        .unwrap()
        .id;
    let id = Uuid::now_v7();
    let create = |database: DatabaseId| {
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    };

    let (in_first, in_second) = tokio::join!(create(first), create(second));

    let made = [&in_first, &in_second]
        .into_iter()
        .filter(|created| created.is_ok())
        .count();
    assert_eq!(made, 1, "{in_first:?} {in_second:?}");
    assert!(
        [&in_first, &in_second]
            .into_iter()
            .any(|created| matches!(created, Err(DatabaseSyncError::IdTaken))),
        "{in_first:?} {in_second:?}"
    );
    assert_eq!(claim_rows(&pool).await, 0);
    // The database that lost the id syncs under a new one.
    let lost = if in_first.is_ok() { second } else { first };
    let renewed = create_fresh(&syncs, &owner, lost).await;
    assert_ne!(renewed.id, id);
}

async fn create_fresh(
    syncs: &CutOffSyncs,
    owner: &MacroUserIdStr<'static>,
    database: DatabaseId,
) -> crate::domain::models::DatabaseSync {
    syncs
        .create_sync(
            edits(owner, database),
            NewSync {
                id: Uuid::now_v7(),
                source: SyncSource::GranolaMeetings,
            },
        )
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_table_deleted_before_its_claim_is_finished_retires_the_claim(pool: PgPool) {
    let (syncs, tables, databases, owner, database) = cut_off_syncs(&pool).await;
    let before = table_count(&databases, database).await;
    let reached = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    *tables.held.lock().unwrap() = Some((reached.clone(), release.clone()));
    let first = Uuid::now_v7();

    // The create commits its table, then pauses before storing its sync.
    let paused = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id: first,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    });
    reached.notified().await;
    // The owner deletes the table before any create stores its sync.
    databases
        .apply_ops(
            edits(&owner, database),
            databases::domain::models::Viewer {
                user_id: owner.clone(),
                acting_bot: None,
            },
            databases::domain::models::OpBatch::from(vec![models_databases::DatabaseOp::Table {
                table: crate::domain::source::table_id(first),
                change: models_databases::TableChange::Delete,
            }]),
        )
        .await
        .unwrap();

    release.notify_one();
    let resumed = paused.await.unwrap();

    assert!(
        matches!(resumed, Err(DatabaseSyncError::ClaimEnded)),
        "{resumed:?}"
    );
    assert_eq!(table_count(&databases, database).await, before);
    assert_eq!(claim_rows(&pool).await, 0);
    // A create under a fresh id makes one new table and one sync.
    let fresh = create_fresh(&syncs, &owner, database).await;
    assert_ne!(fresh.id, first);
    assert_eq!(table_count(&databases, database).await, before + 1);
    assert_eq!(
        syncs.list_syncs(edits(&owner, database)).await.unwrap(),
        vec![fresh]
    );
    // The deleted table's id is never claimed again.
    let retired = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM database_sync_tombstones WHERE sync_id = $1) AS "retired!""#,
        first,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(retired);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stop_waits_for_a_claimed_table_write_already_past_its_fence(pool: PgPool) {
    let (syncs, _, databases, owner, database) = cut_off_syncs(&pool).await;
    let before = table_count(&databases, database).await;
    // Hold every new table's commit at a deferred check until the test lets
    // go.
    sqlx::raw_sql(
        r#"
        CREATE FUNCTION hold_commit() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            PERFORM pg_advisory_lock_shared(4243);
            RETURN NULL;
        END;
        $$;
        CREATE CONSTRAINT TRIGGER hold_commit AFTER INSERT ON database_tables
            DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION hold_commit();
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut holder = pool.acquire().await.unwrap();
    sqlx::raw_sql("SELECT pg_advisory_lock(4243)")
        .execute(&mut *holder)
        .await
        .unwrap();
    let proposed = Uuid::now_v7();

    // The create's table write passes its fence and waits at its commit.
    let creating = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id: proposed,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    });
    until_lock_waiter(&pool, None, Some(4243)).await;

    // A stop by the proposed id waits for that write, so it never lands
    // after the stop.
    let mut stopping = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move { syncs.delete_sync(receipt, proposed).await }
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), &mut stopping)
            .await
            .is_err(),
        "the stop waits for the table write"
    );
    sqlx::raw_sql("SELECT pg_advisory_unlock(4243)")
        .execute(&mut *holder)
        .await
        .unwrap();

    stopping.await.unwrap().unwrap();
    let created = creating.await.unwrap();
    assert!(
        matches!(created, Err(DatabaseSyncError::ClaimEnded)),
        "{created:?}"
    );
    // A stop keeps the table it made; no sync and no claim remain.
    assert_eq!(table_count(&databases, database).await, before + 1);
    assert!(
        syncs
            .list_syncs(edits(&owner, database))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(claim_rows(&pool).await, 0);
}

/// A pool whose connections name themselves `name`, so a test trigger can
/// tell their transactions apart.
async fn named_pool(pool: &PgPool, name: &str) -> PgPool {
    sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect_with((*pool.connect_options()).clone().application_name(name))
        .await
        .unwrap()
}

/// Until a backend named `name` waits for a lock in this test's database.
async fn until_waiting(pool: &PgPool, name: &str) {
    until_lock_waiter(pool, Some(name), None).await;
}

/// Until a backend of this test's database waits for a lock: one named
/// `name`, or one waiting on advisory key `advisory`. Postgres signals no
/// event when a backend starts waiting, and a notification is only
/// delivered at commit, so `pg_locks` is the only witness; the wait is one
/// statement, looping inside the server.
async fn until_lock_waiter(pool: &PgPool, name: Option<&str>, advisory: Option<i64>) {
    sqlx::raw_sql(
        r#"
        CREATE OR REPLACE FUNCTION wait_for_lock_waiter(p_name TEXT, p_key BIGINT)
        RETURNS BOOLEAN LANGUAGE plpgsql AS $$
        DECLARE
            deadline TIMESTAMPTZ := clock_timestamp() + INTERVAL '20 seconds';
        BEGIN
            WHILE clock_timestamp() < deadline LOOP
                IF EXISTS (
                    SELECT 1 FROM pg_locks l JOIN pg_stat_activity a ON a.pid = l.pid
                    WHERE NOT l.granted AND a.datname = current_database()
                        AND (p_name IS NULL OR a.application_name = p_name)
                        AND (p_key IS NULL OR (l.locktype = 'advisory' AND l.objid = p_key))
                ) THEN
                    RETURN true;
                END IF;
                PERFORM pg_sleep(0.005);
            END LOOP;
            RETURN false;
        END;
        $$;
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
    // Test-chosen names and keys, written in as literals: the function is
    // the test's own, so a checked query cannot name it.
    let name = name.map_or("NULL".to_string(), |name| format!("'{name}'"));
    let advisory = advisory.map_or("NULL".to_string(), |key| key.to_string());
    tokio::time::timeout(
        std::time::Duration::from_secs(20),
        sqlx::raw_sql(&format!("SELECT wait_for_lock_waiter({name}, {advisory})")).execute(pool),
    )
    .await
    .expect("no backend waited")
    .unwrap();
}

/// Delete a synced table and stop its sync at once, one of them held after
/// it tombstoned the id until the other waits: both finish, with no sync
/// left and one tombstone.
async fn delete_table_and_stop(pool: PgPool, held: &'static str) {
    let (_, _, sync) = granola_sync(&pool, vec![]).await;
    // Hold the named transaction right after it tombstones the id.
    sqlx::raw_sql(
        r#"
        CREATE FUNCTION hold_after_tombstone() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF current_setting('application_name') = TG_ARGV[0] THEN
                PERFORM pg_advisory_lock_shared(4244);
            END IF;
            RETURN NULL;
        END;
        $$;
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(&format!(
        "CREATE TRIGGER hold_after_tombstone AFTER INSERT ON database_sync_tombstones \
         FOR EACH ROW EXECUTE FUNCTION hold_after_tombstone('{held}')"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let mut holder = pool.acquire().await.unwrap();
    sqlx::raw_sql("SELECT pg_advisory_lock(4244)")
        .execute(&mut *holder)
        .await
        .unwrap();
    let tables = named_pool(&pool, "table").await;
    let stops = PgSyncsRepo::new(named_pool(&pool, "stop").await);
    let delete_table = {
        let table = *sync.table_id.as_uuid();
        move || async move {
            sqlx::query!("DELETE FROM database_tables WHERE id = $1", table)
                .execute(&tables)
                .await
                .map(|_| ())
        }
    };
    let stop = {
        let sync = sync.clone();
        move || async move { stops.delete_sync(sync.database_id, sync.id).await }
    };

    let (first, second) = if held == "table" {
        let first = tokio::spawn(delete_table());
        until_waiting(&pool, "table").await;
        let second = tokio::spawn(stop());
        until_waiting(&pool, "stop").await;
        (
            tokio::spawn(async move { first.await.unwrap().map_err(|error| error.to_string()) }),
            tokio::spawn(async move {
                second
                    .await
                    .unwrap()
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            }),
        )
    } else {
        let first = tokio::spawn(stop());
        until_waiting(&pool, "stop").await;
        let second = tokio::spawn(delete_table());
        until_waiting(&pool, "table").await;
        (
            tokio::spawn(async move {
                first
                    .await
                    .unwrap()
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            }),
            tokio::spawn(async move { second.await.unwrap().map_err(|error| error.to_string()) }),
        )
    };
    sqlx::raw_sql("SELECT pg_advisory_unlock(4244)")
        .execute(&mut *holder)
        .await
        .unwrap();

    let (first, second) = (first.await.unwrap(), second.await.unwrap());
    assert!(first.is_ok() && second.is_ok(), "{first:?} {second:?}");
    let left = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM database_syncs WHERE id = $1"#,
        sync.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let tombstones = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM database_sync_tombstones WHERE sync_id = $1"#,
        sync.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((left, tombstones), (0, 1));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_table_delete_held_after_its_tombstone_and_a_stop_both_finish(pool: PgPool) {
    delete_table_and_stop(pool, "table").await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stop_held_after_its_tombstone_and_a_table_delete_both_finish(pool: PgPool) {
    delete_table_and_stop(pool, "stop").await;
}

/// Hold any transaction named `name` at an `AFTER` row trigger `trigger`
/// on `table` (`when`, e.g. `DELETE`), on advisory key `key`, until the
/// returned connection lets go.
async fn hold_at(
    pool: &PgPool,
    trigger: &str,
    when: &str,
    table: &str,
    name: &str,
    key: i64,
) -> sqlx::pool::PoolConnection<sqlx::Postgres> {
    sqlx::raw_sql(
        r#"
        CREATE OR REPLACE FUNCTION hold_named() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF current_setting('application_name') = TG_ARGV[0] THEN
                PERFORM pg_advisory_lock_shared(TG_ARGV[1]::BIGINT);
            END IF;
            RETURN NULL;
        END;
        $$;
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::raw_sql(&format!(
        "CREATE TRIGGER {trigger} AFTER {when} ON {table} \
         FOR EACH ROW EXECUTE FUNCTION hold_named('{name}', '{key}')"
    ))
    .execute(pool)
    .await
    .unwrap();
    let mut holder = pool.acquire().await.unwrap();
    sqlx::query_scalar!("SELECT pg_advisory_lock($1)::text", key)
        .fetch_one(&mut *holder)
        .await
        .unwrap();
    holder
}

async fn let_go(mut holder: sqlx::pool::PoolConnection<sqlx::Postgres>, key: i64) {
    sqlx::query_scalar!("SELECT pg_advisory_unlock($1)", key)
        .fetch_one(&mut *holder)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_promotion_past_its_table_and_a_permanent_database_delete_both_finish(pool: PgPool) {
    let (syncs, tables, _, owner, database) = cut_off_syncs(&pool).await;
    let reached = Arc::new(tokio::sync::Notify::new());
    *tables.held.lock().unwrap() = Some((reached.clone(), Arc::default()));
    let first = Uuid::now_v7();
    // A create commits its table and claim, then stops before promoting.
    let cut_off = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id: first,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    });
    reached.notified().await;
    cut_off.abort();
    let _ = cut_off.await;
    let table = crate::domain::source::table_id(first);
    // The delete is held once it holds the database entity and has
    // cascaded to the syncs and claims, before it reaches the tables.
    let holder = hold_at(
        &pool,
        "aaa_hold_after_cascades",
        "DELETE",
        "database_entities",
        "delete",
        4245,
    )
    .await;
    let deletes = named_pool(&pool, "delete").await;
    let finishes = PgSyncsRepo::new(named_pool(&pool, "finish").await);

    let deleting = tokio::spawn(async move {
        sqlx::query!(
            "DELETE FROM database_entities WHERE database_id = $1",
            database.as_uuid()
        )
        .execute(&deletes)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
    });
    until_lock_waiter(&pool, Some("delete"), Some(4245)).await;
    let finishing = tokio::spawn({
        let owner = owner.clone();
        async move {
            finishes
                .finish_claim(crate::domain::models::NewSyncRecord {
                    id: first,
                    database_id: database,
                    table_id: table,
                    created_by: owner,
                    source: SyncSource::GranolaMeetings,
                    columns: vec![],
                })
                .await
                .map_err(|error| error.to_string())
        }
    });
    until_waiting(&pool, "finish").await;
    let_go(holder, 4245).await;

    let (deleted, finished) = (deleting.await.unwrap(), finishing.await.unwrap());
    assert!(deleted.is_ok(), "{deleted:?}");
    assert!(
        matches!(finished, Ok(crate::domain::models::FinishedClaim::Ended)),
        "{finished:?}"
    );
    let left = sqlx::query_scalar!(
        r#"SELECT (SELECT COUNT(*) FROM database_syncs WHERE id = $1)
            + (SELECT COUNT(*) FROM database_sync_claims WHERE sync_id = $1)
            + (SELECT COUNT(*) FROM database_tables WHERE id = $2) AS "left!""#,
        first,
        table.as_uuid(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_a_stop_and_a_late_promotion_of_one_sync_all_finish(pool: PgPool) {
    let (_, _, sync) = granola_sync(&pool, vec![]).await;
    let lease = PgSyncsRepo::new(pool.clone())
        .claim_due(std::time::Duration::from_secs(600))
        .await
        .unwrap()
        .unwrap()
        .lease;
    let workers = named_pool(&pool, "worker").await;
    let entity_access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        workers.clone(),
    )));
    let tables = DatabasesServiceTables::new(Arc::new(databases::wiring::build_service(
        workers,
        entity_access,
        Unheard,
        NoopMacroEventBroker,
    )));
    // The run is held right after its fence recorded the row it writes.
    let holder = hold_at(
        &pool,
        "hold_after_fence",
        "INSERT",
        "database_sync_rows",
        "worker",
        4246,
    )
    .await;

    let writing = tokio::spawn({
        let sync = sync.clone();
        async move {
            let row = models_databases::RowId::from_uuid(Uuid::now_v7());
            let written = [crate::domain::ports::WrittenRow {
                external_id: "note_kickoff".to_string(),
                row_id: row,
                fingerprint: [1; 32],
                revision: None,
            }];
            tables
                .apply_fenced(
                    edits(&sync.created_by, sync.database_id),
                    databases::domain::models::Viewer {
                        user_id: sync.created_by.clone(),
                        acting_bot: None,
                    },
                    vec![models_databases::DatabaseOp::Rows {
                        table: sync.table_id,
                        change: models_databases::RowsChange::Insert {
                            rows: vec![vec![CellWrite {
                                column: sync.columns[0].column,
                                value: CellValue::Text("Kickoff".to_string()),
                            }]],
                            ids: Some(vec![row]),
                        },
                    }],
                    crate::domain::ports::SyncFence {
                        sync_id: sync.id,
                        lease,
                        written: &written,
                    },
                )
                .await
                .map(|_| ())
                .map_err(|error| format!("{error:?}"))
        }
    });
    until_lock_waiter(&pool, Some("worker"), Some(4246)).await;
    let stopping = tokio::spawn({
        let stops = PgSyncsRepo::new(named_pool(&pool, "stop").await);
        let sync = sync.clone();
        async move {
            stops
                .delete_sync(sync.database_id, sync.id)
                .await
                .map_err(|error| error.to_string())
        }
    });
    until_waiting(&pool, "stop").await;
    // A second create of the same claim reaches its promotion late.
    let mut finishing = tokio::spawn({
        let finishes = PgSyncsRepo::new(named_pool(&pool, "finish").await);
        let sync = sync.clone();
        async move {
            finishes
                .finish_claim(crate::domain::models::NewSyncRecord {
                    id: sync.id,
                    database_id: sync.database_id,
                    table_id: sync.table_id,
                    created_by: sync.created_by.clone(),
                    source: sync.source.clone(),
                    columns: sync.columns.clone(),
                })
                .await
                .map_err(|error| error.to_string())
        }
    });
    let finished_early = tokio::select! {
        finished = &mut finishing => Some(finished.unwrap()),
        () = until_waiting(&pool, "finish") => None,
    };
    // A promotion that answered without waiting leaves the wait for it
    // running in the server; end it, so the test's database can go.
    sqlx::raw_sql(
        "SELECT pg_cancel_backend(pid) FROM pg_stat_activity \
         WHERE datname = current_database() AND pid <> pg_backend_pid() \
             AND query LIKE 'SELECT wait_for_lock_waiter%'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let_go(holder, 4246).await;

    let finished = match finished_early {
        Some(finished) => finished,
        None => finishing.await.unwrap(),
    };
    let (written, stopped) = (writing.await.unwrap(), stopping.await.unwrap());
    assert!(written.is_ok(), "{written:?}");
    assert!(matches!(stopped, Ok(true)), "{stopped:?}");
    assert!(
        matches!(
            finished,
            Ok(crate::domain::models::FinishedClaim::Live(_)
                | crate::domain::models::FinishedClaim::Ended)
        ),
        "{finished:?}"
    );
    let left = sqlx::query!(
        r#"SELECT (SELECT COUNT(*) FROM database_syncs WHERE id = $1) AS "syncs!",
            (SELECT COUNT(*) FROM database_sync_tombstones WHERE sync_id = $1) AS "tombstones!""#,
        sync.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((left.syncs, left.tombstones), (0, 1));
}
