//! Reads of a pipeline never hold off its edits, and still answer at one version.
use super::*;
use databases_core::models::{AppliedOps, CardPosition, OpBatch, TableDetail, Viewer};
use databases_core::storage::{
    DatabaseStorageService, DatabaseStorageTransactions, StorageRow, StorageRowProjection,
    StorageRows, StorageRowsQuery, StorageRowsRead, StorageTableRows,
};
use properties_types::service::property_value::PropertyValue;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::{mpsc, watch};

/// What happens where a read stops, in place of waiting for the release.
type AtStop = Box<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// Storage whose reads stop partway, after they have read the table's
/// version, until the test releases them; once released, reads go through.
struct HeldReads {
    inner: Arc<DatabaseService>,
    reached: mpsc::UnboundedSender<()>,
    release: watch::Receiver<bool>,
    at_stop: Option<AtStop>,
    refuse_writes: bool,
    rows_reads: AtomicUsize,
    tables_read: AtomicUsize,
}

impl HeldReads {
    async fn hold(&self) {
        if let Some(at_stop) = &self.at_stop {
            at_stop().await;
            return;
        }
        if *self.release.borrow() {
            return;
        }
        self.reached.send(()).unwrap();
        self.release.clone().wait_for(|go| *go).await.unwrap();
    }
}

/// A rows read's projection, stopped before it looks up activity.
struct HeldProjection<'a, P> {
    inner: &'a P,
    storage: &'a HeldReads,
}

impl<P: StorageRowProjection> StorageRowProjection for HeldProjection<'_, P> {
    fn columns(&self) -> &[ColumnId] {
        self.inner.columns()
    }
    fn check_budget(&self) -> Result<(), DatabaseError> {
        self.inner.check_budget()
    }
    async fn project(
        &self,
        columns: &[ColumnId],
        rows: &mut [StorageRow],
    ) -> Result<(), DatabaseError> {
        self.storage.hold().await;
        self.inner.project(columns, rows).await
    }
    fn sort_columns(&self) -> &[ColumnId] {
        self.inner.sort_columns()
    }
    async fn sort_ranks(
        &self,
        sorted_columns: &[ColumnId],
        rows: &[StorageRow],
    ) -> Result<HashMap<(ColumnId, RowId), u64>, DatabaseError> {
        self.inner.sort_ranks(sorted_columns, rows).await
    }
}

impl DatabaseStorageService for HeldReads {
    async fn storage_view_positions(
        &self,
        id: DatabaseId,
        table: TableId,
        view: ViewId,
    ) -> Result<Vec<CardPosition>, DatabaseError> {
        let positions = self.inner.storage_view_positions(id, table, view).await;
        self.hold().await;
        positions
    }
    async fn storage_tables(
        &self,
        id: DatabaseId,
        viewer: Option<&Viewer>,
    ) -> Result<Vec<TableDetail>, DatabaseError> {
        let tables = self.inner.storage_tables(id, viewer).await;
        self.hold().await;
        tables
    }
    async fn storage_rows(
        &self,
        id: DatabaseId,
        table: TableId,
        query: StorageRowsQuery,
    ) -> Result<StorageRows, DatabaseError> {
        self.inner.storage_rows(id, table, query).await
    }
    async fn storage_rows_projected<P: StorageRowProjection>(
        &self,
        id: DatabaseId,
        table: TableId,
        viewer: Option<&Viewer>,
        query: StorageRowsQuery,
        projection: &P,
    ) -> Result<StorageRows, DatabaseError> {
        self.rows_reads.fetch_add(1, Ordering::SeqCst);
        let held = HeldProjection {
            inner: projection,
            storage: self,
        };
        self.inner
            .storage_rows_projected(id, table, viewer, query, &held)
            .await
    }
    async fn storage_row_cells(
        &self,
        id: DatabaseId,
        table: TableId,
        rows: &[RowId],
    ) -> Result<Vec<StorageRow>, DatabaseError> {
        self.inner.storage_row_cells(id, table, rows).await
    }
    async fn storage_tables_rows(
        &self,
        reads: &[StorageRowsRead],
        viewer: Option<&Viewer>,
    ) -> Result<Vec<StorageTableRows>, DatabaseError> {
        self.tables_read.fetch_add(reads.len(), Ordering::SeqCst);
        let rows = self.inner.storage_tables_rows(reads, viewer).await;
        self.hold().await;
        rows
    }
    async fn apply_storage_ops(
        &self,
        id: DatabaseId,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<AppliedOps, DatabaseError> {
        self.inner.apply_storage_ops(id, viewer, batch).await
    }
}

impl DatabaseStorageTransactions for HeldReads {
    type Transaction = <DatabaseService as DatabaseStorageTransactions>::Transaction;
    async fn apply_storage_ops_in(
        &self,
        transaction: &mut Self::Transaction,
        id: DatabaseId,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<AppliedOps, DatabaseError> {
        if self.refuse_writes {
            return Err(DatabaseError::VersionConflict);
        }
        self.inner
            .apply_storage_ops_in(transaction, id, viewer, batch)
            .await
    }
}

type HeldService =
    PipelineServiceImpl<PgPipelineRepo<PgCellStore<PropertiesPgRepo>>, HeldReads, Access, Stages>;

/// A service whose reads stop partway, the receiver told each time one
/// stops, and the sender that lets them all go on.
fn held(
    pool: &PgPool,
    db: Arc<DatabaseService>,
    a: &Arc<Access>,
) -> (
    HeldService,
    mpsc::UnboundedReceiver<()>,
    watch::Sender<bool>,
) {
    let (service, _, stopped, release) = held_with(pool, db, a, None, false);
    (service, stopped, release)
}

/// [`held`], with its storage, running `at_stop` where reads stop, and
/// refusing the held service's own writes when `refuse_writes`.
fn held_with(
    pool: &PgPool,
    db: Arc<DatabaseService>,
    a: &Arc<Access>,
    at_stop: Option<AtStop>,
    refuse_writes: bool,
) -> (
    HeldService,
    Arc<HeldReads>,
    mpsc::UnboundedReceiver<()>,
    watch::Sender<bool>,
) {
    let (reached, stopped) = mpsc::unbounded_channel();
    let (release, released) = watch::channel(false);
    let storage = Arc::new(HeldReads {
        inner: db,
        reached,
        release: released,
        at_stop,
        refuse_writes,
        rows_reads: AtomicUsize::new(0),
        tables_read: AtomicUsize::new(0),
    });
    let service = PipelineServiceImpl::new(
        PgPipelineRepo::new(
            pool.clone(),
            PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
        ),
        storage.clone(),
        a.clone(),
        Stages,
    );
    (service, storage, stopped, release)
}

/// A teammate who saves a Stage edit to the deal each time a read stops,
/// switching between two options so that every save moves the table.
struct Teammate {
    service: Arc<Service>,
    access: Arc<Access>,
    pipeline: Pipeline,
    row: RowId,
    stage: ColumnId,
    options: [OptionId; 2],
    tries: AtomicUsize,
    saved: AtomicUsize,
}

impl Teammate {
    async fn edit(&self) {
        let option = self.options[self.tries.fetch_add(1, Ordering::SeqCst) % 2];
        let edit = stage_edit(&self.pipeline, (self.row, self.stage, option));
        if write(&self.service, &self.access, &self.pipeline, edit)
            .await
            .is_ok()
        {
            self.saved.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// Sets the deal's Stage to the option.
fn stage_edit(p: &Pipeline, (row, stage, option): (RowId, ColumnId, OptionId)) -> Vec<DatabaseOp> {
    vec![DatabaseOp::Rows {
        table: p.table_id,
        change: RowsChange::Update {
            changes: RowChanges::Uniform {
                rows: vec![row],
                cells: vec![CellWrite {
                    column: stage,
                    value: CellValue::Options(vec![OptionRef::Id(option)]),
                }],
            },
        },
    }]
}

/// A company pipeline with one deal, its Stage column and its "Won" option.
async fn deal(
    pool: &PgPool,
) -> (
    Service,
    Arc<DatabaseService>,
    Arc<Access>,
    Pipeline,
    RowId,
    ColumnId,
    OptionId,
) {
    let (s, db, a, team, company) = fixture(pool).await;
    let (p, row, stage, won) = deal_of(&s, &a, team, company).await;
    (s, db, a, p, row, stage, won)
}

/// A new company pipeline in `team` with one deal for `company`, its Stage
/// column and its "Won" option.
async fn deal_of(
    s: &Service,
    a: &Access,
    team: Uuid,
    company: Uuid,
) -> (Pipeline, RowId, ColumnId, OptionId) {
    let p = create(s, team, PipelineRecordType::Company).await;
    let row = inserted(&write(s, a, &p, vec![insert(&p, company)]).await.unwrap());
    let detail = s
        .table(access(a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    let stage = detail.columns[1].column.id;
    let won = OptionId::from_uuid(detail.columns[1].definition.property_options[1].id);
    (p, row, stage, won)
}

/// A [`Teammate`] switching the deal between "Won" and "Lead", and the stop
/// that has them save an edit each time a read stops.
async fn keeps_moving(
    s: Service,
    a: &Arc<Access>,
    p: &Pipeline,
    (row, stage, won): (RowId, ColumnId, OptionId),
) -> (Arc<Teammate>, AtStop) {
    let detail = s
        .table(access(a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    let lead = OptionId::from_uuid(detail.columns[1].definition.property_options[0].id);
    let teammate = Arc::new(Teammate {
        service: Arc::new(s),
        access: a.clone(),
        pipeline: p.clone(),
        row,
        stage,
        options: [won, lead],
        tries: AtomicUsize::new(0),
        saved: AtomicUsize::new(0),
    });
    let edits = teammate.clone();
    let at_stop: AtStop = Box::new(move || {
        let teammate = edits.clone();
        Box::pin(async move { teammate.edit().await })
    });
    (teammate, at_stop)
}

/// Saves `won` as the deal's Stage once `reads` reads have stopped, then
/// lets them go on.
async fn edit_while_held(
    s: &Service,
    a: &Access,
    p: &Pipeline,
    edit: (RowId, ColumnId, OptionId),
    reads: usize,
    stopped: &mut mpsc::UnboundedReceiver<()>,
    release: &watch::Sender<bool>,
) -> Result<Vec<OpResult>, PipelineError> {
    for _ in 0..reads {
        tokio::time::timeout(Duration::from_secs(30), stopped.recv())
            .await
            .expect("each read stops")
            .unwrap();
    }
    let saved = write(s, a, p, stage_edit(p, edit)).await;
    release.send(true).unwrap();
    saved
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_edit_saves_while_reads_of_its_rows_are_out(pool: PgPool) {
    let (s, db, a, p, row, stage, won) = deal(&pool).await;
    let (h, mut stopped, release) = held(&pool, db, &a);
    let read = || async {
        h.query_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            StorageRowsQuery::default(),
        )
        .await
    };
    let (one, two, three, saved) = tokio::join!(
        read(),
        read(),
        read(),
        edit_while_held(&s, &a, &p, (row, stage, won), 3, &mut stopped, &release)
    );
    saved.expect("an edit saves while reads of its pipeline are out");
    let version = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap()
        .table
        .version;
    // Each read answers with the rows at the version it reports.
    for read in [one, two, three] {
        let read = read.unwrap();
        assert_eq!(read.version, version);
        assert_eq!(
            read.rows[0].cells[&stage],
            PropertyValue::SelectOption(vec![won.into_uuid()])
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_edit_saves_while_a_read_of_its_table_is_out(pool: PgPool) {
    let (s, db, a, p, row, stage, won) = deal(&pool).await;
    let (h, mut stopped, release) = held(&pool, db, &a);
    let (read, saved) = tokio::join!(
        async {
            h.table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
                .await
        },
        edit_while_held(&s, &a, &p, (row, stage, won), 1, &mut stopped, &release)
    );
    saved.expect("an edit saves while a read of its pipeline's table is out");
    let version = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap()
        .table
        .version;
    // The table read stopped before the edit, so it is read again at the
    // edit's version rather than answering with a version already gone.
    assert_eq!(read.unwrap().table.version, version);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_edit_saves_while_a_read_of_its_board_is_out(pool: PgPool) {
    let (s, db, a, p, row, stage, won) = deal(&pool).await;
    let board = ViewId::from_uuid(Uuid::now_v7());
    let create_board: DatabaseOp = serde_json::from_value(json!({
        "kind": "view", "table": p.table_id, "view": board,
        "change": {"kind": "create", "view": {
            "name": "Sales board", "query": {"filter": null},
            "layout": {"kind": "board", "groupBy": stage, "title": p.primary_column_id,
                "cardFields": [], "lanes": [], "hideEmptyLanes": false}
        }}
    }))
    .unwrap();
    write(&s, &a, &p, vec![create_board]).await.unwrap();
    let (h, mut stopped, release) = held(&pool, db, &a);
    let (read, saved) = tokio::join!(
        async {
            h.view_positions(
                access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
                board,
            )
            .await
        },
        edit_while_held(&s, &a, &p, (row, stage, won), 1, &mut stopped, &release)
    );
    saved.expect("an edit saves while a read of its pipeline's board is out");
    read.unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_edit_saves_while_a_read_of_its_deal_is_out(pool: PgPool) {
    let (s, db, a, p, row, stage, won) = deal(&pool).await;
    let (h, mut stopped, release) = held(&pool, db, &a);
    let (read, saved) = tokio::join!(
        async {
            h.read_rows(
                access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
                &[row],
            )
            .await
        },
        edit_while_held(&s, &a, &p, (row, stage, won), 1, &mut stopped, &release)
    );
    saved.expect("an edit saves while a read of one of its pipeline's deals is out");
    // The read stopped before the edit, so it is read again and shows it.
    assert_eq!(
        read.unwrap()[0].cells[&stage],
        PropertyValue::SelectOption(vec![won.into_uuid()])
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_read_a_teammate_keeps_moving_fails_as_a_conflict_after_three_reads(pool: PgPool) {
    let (s, db, a, p, row, stage, won) = deal(&pool).await;
    let (teammate, at_stop) = keeps_moving(s, &a, &p, (row, stage, won)).await;
    let (h, storage, _stopped, _release) = held_with(&pool, db, &a, Some(at_stop), false);
    let conflict = |error| {
        matches!(
            error,
            PipelineError::Database(DatabaseError::VersionConflict)
        )
    };

    let rows = h
        .query_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            StorageRowsQuery::default(),
        )
        .await;
    assert!(conflict(rows.unwrap_err()));
    // Every edit saved while the reads were out.
    assert_eq!(storage.rows_reads.load(Ordering::SeqCst), 3);
    assert_eq!(teammate.saved.load(Ordering::SeqCst), 3);

    let table = h
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await;
    assert!(conflict(table.unwrap_err()));
    assert_eq!(teammate.saved.load(Ordering::SeqCst), 6);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_read_shows_an_activity_column_another_read_adds_during_it(pool: PgPool) {
    let (s, db, a, p, ..) = deal(&pool).await;
    super::activity::legacy(&pool, &s, &a, &p).await;
    let s = Arc::new(s);
    let (reader, a2, id) = (s.clone(), a.clone(), p.id);
    let stops = Arc::new(AtomicUsize::new(0));
    // This reader's own upgrade stops first, reading the table under its
    // write lock, and then fails; the other reader's upgrade commits while
    // this reader's read is out.
    let at_stop: AtStop = Box::new(move || {
        let (reader, a, stops) = (reader.clone(), a2.clone(), stops.clone());
        Box::pin(async move {
            if stops.fetch_add(1, Ordering::SeqCst) == 0 {
                return;
            }
            reader
                .table(access(&a, id, EntityType::CrmPipeline, OWNER).await)
                .await
                .unwrap();
        })
    });
    let (h, _storage, _stopped, _release) = held_with(&pool, db, &a, Some(at_stop), true);
    let table = h
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    let upgraded = PgPipelineRepo::new(
        pool.clone(),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
    )
    .get_many(&[p.id])
    .await
    .unwrap()
    .pop()
    .unwrap()
    .last_activity_column_id
    .expect("the other reader added the activity column");
    let activity = table
        .columns
        .iter()
        .find(|column| column.column.id == upgraded)
        .expect("the read shows the activity column");
    assert!(!activity.writable);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_page_after_a_row_gone_from_the_result_is_read_once(pool: PgPool) {
    let (_s, db, a, p, ..) = deal(&pool).await;
    let (h, storage, _stopped, release) = held_with(&pool, db, &a, None, false);
    release.send(true).unwrap();
    let read = h
        .query_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            StorageRowsQuery {
                after: Some(RowId::from_uuid(Uuid::now_v7())),
                ..Default::default()
            },
        )
        .await;
    assert!(matches!(
        read,
        Err(PipelineError::Database(DatabaseError::VersionConflict))
    ));
    // No write moved the table, so reading the page again could not help.
    assert_eq!(storage.rows_reads.load(Ordering::SeqCst), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_edit_saves_while_a_read_of_its_records_entries_is_out(pool: PgPool) {
    let (s, db, a, team, company) = fixture(&pool).await;
    let (other, ..) = deal_of(&s, &a, team, company).await;
    let (p, row, stage, won) = deal_of(&s, &a, team, company).await;
    let (h, storage, mut stopped, release) = held_with(&pool, db, &a, None, false);
    let (viewer, records) = (user(OWNER), [company]);
    let (read, saved) = tokio::join!(
        h.entries(&viewer, PipelineRecordType::Company, &records),
        edit_while_held(&s, &a, &p, (row, stage, won), 1, &mut stopped, &release)
    );
    saved.expect("an edit saves while a read of its record's entries is out");
    let entries = read.unwrap();
    assert_eq!(entries.len(), 2);
    // The read stopped before the edit, so the edited pipeline is read again
    // and shows it; the other pipeline is read once.
    let edited = entries
        .iter()
        .find(|entry| entry.pipeline.pipeline.id == p.id)
        .unwrap();
    assert_eq!(
        edited.cells[&stage],
        PropertyValue::SelectOption(vec![won.into_uuid()])
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.pipeline.pipeline.id == other.id)
    );
    assert_eq!(storage.tables_read.load(Ordering::SeqCst), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn entries_a_teammate_keeps_moving_fail_as_a_conflict_after_three_reads(pool: PgPool) {
    let (s, db, a, team, company) = fixture(&pool).await;
    let (p, row, stage, won) = deal_of(&s, &a, team, company).await;
    let (teammate, at_stop) = keeps_moving(s, &a, &p, (row, stage, won)).await;
    let (h, storage, _stopped, _release) = held_with(&pool, db, &a, Some(at_stop), false);
    let read = h
        .entries(&user(OWNER), PipelineRecordType::Company, &[company])
        .await;
    assert!(matches!(
        read,
        Err(PipelineError::Database(DatabaseError::VersionConflict))
    ));
    // Every edit saved while the reads were out.
    assert_eq!(storage.tables_read.load(Ordering::SeqCst), 3);
    assert_eq!(teammate.saved.load(Ordering::SeqCst), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn entries_show_an_activity_column_a_read_adds_during_them(pool: PgPool) {
    let (s, db, a, team, company) = fixture(&pool).await;
    let (p, ..) = deal_of(&s, &a, team, company).await;
    super::activity::legacy(&pool, &s, &a, &p).await;
    let s = Arc::new(s);
    let (reader, a2, id) = (s.clone(), a.clone(), p.id);
    let stops = Arc::new(AtomicUsize::new(0));
    // A read of the pipeline adds its activity column while the entries are
    // read the first time.
    let at_stop: AtStop = Box::new(move || {
        let (reader, a, stops) = (reader.clone(), a2.clone(), stops.clone());
        Box::pin(async move {
            if stops.fetch_add(1, Ordering::SeqCst) > 0 {
                return;
            }
            reader
                .table(access(&a, id, EntityType::CrmPipeline, OWNER).await)
                .await
                .unwrap();
        })
    });
    let (h, _storage, _stopped, _release) = held_with(&pool, db, &a, Some(at_stop), false);
    let entries = h
        .entries(&user(OWNER), PipelineRecordType::Company, &[company])
        .await
        .unwrap();
    let upgraded = PgPipelineRepo::new(
        pool.clone(),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
    )
    .get_many(&[p.id])
    .await
    .unwrap()
    .pop()
    .unwrap()
    .last_activity_column_id
    .expect("the other read added the activity column");
    let activity = entries[0]
        .columns
        .iter()
        .find(|column| column.column.id == upgraded)
        .expect("the entries show the activity column");
    assert!(!activity.writable);
}
