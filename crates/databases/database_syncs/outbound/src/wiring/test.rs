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
use databases_types::{CellValue, CellWrite, DatabaseId};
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
use teams::outbound::team_repo::TeamRepositoryImpl;
use uuid::Uuid;

use super::*;
use database_syncs_core::models::{GranolaField, NewSync, SyncField, SyncSource, SyncStatus};
use database_syncs_core::ports::{DatabaseSyncsRepo, DatabaseSyncsService, SyncTables};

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
        .source_changed(
            &owner,
            database_syncs_core::models::SourceKind::GranolaMeetings,
        )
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
) -> (
    Syncs,
    Arc<Databases>,
    database_syncs_core::models::DatabaseSync,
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

fn link_column(sync: &database_syncs_core::models::DatabaseSync) -> databases_types::ColumnId {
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
    let tables = DatabasesServiceTables::new(databases.clone());
    let refused = tables
        .apply(
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                sync.created_by.clone(),
                &sync.database_id.to_string(),
                EntityType::Database,
            ),
            databases::domain::models::Viewer {
                user_id: sync.created_by.clone(),
                acting_bot: None,
            },
            vec![databases_types::DatabaseOp::Rows {
                table: sync.table_id,
                change: databases_types::RowsChange::Insert {
                    rows: vec![vec![CellWrite {
                        column: link_column(&sync),
                        value: CellValue::Link(vec![malformed.clone()]),
                    }]],
                    ids: None,
                },
            }],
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
        let row = databases_types::RowId::from_uuid(Uuid::now_v7());
        async move {
            let written = [database_syncs_core::ports::WrittenRow {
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
                    vec![databases_types::DatabaseOp::Rows {
                        table: sync.table_id,
                        change: databases_types::RowsChange::Insert {
                            rows: vec![vec![CellWrite {
                                column: sync.columns[0].column,
                                value: CellValue::Text(title.to_string()),
                            }]],
                            ids: Some(vec![row]),
                        },
                    }],
                    database_syncs_core::ports::SyncFence {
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
