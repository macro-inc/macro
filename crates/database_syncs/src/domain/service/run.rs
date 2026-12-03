//! One run of a sync: read the source, bring the table's columns in step,
//! then insert, update and delete rows in batches, recording each batch so
//! a run cut short resumes without duplicating rows.

use std::collections::HashMap;
use std::time::Duration;

use databases::domain::models::{DatabaseError, OpRefusal, Viewer};
use databases::domain::ports::CreatorAccess;
use import_notion::domain::ports::NotionConnections;
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{
    CellValue, CellWrite, DatabaseId, DatabaseOp, OptionId, OptionRef, RowChange, RowChanges,
    RowId, RowsChange, TableId,
};
use tracing::Instrument;
use uuid::Uuid;

use super::{DatabaseSyncsServiceImpl, LEASE, SourceError, cadence};
use crate::domain::columns::reconcile;
use crate::domain::models::{
    ClaimedSync, DatabaseSync, DatabaseSyncError, DetachedColumn, FinishedRun, SyncFailure,
    SyncField, SyncId, SyncScan, SyncStatus, SyncedColumn, database_error_class,
};
use crate::domain::plan::{RowDelete, RowInsert, RowRetry, RowUpdate, SourceRow, plan};
use crate::domain::ports::{
    DatabaseSyncsRepo, GranolaMeetings, SyncFence, SyncTables, TeamDirectory, WrittenRow,
};
use crate::domain::source::SourceItem;

/// Rows per write. A run writes, then records, one batch at a time.
const BATCH: usize = 500;
/// Refusals a batch works around before it leaves its untried rows for the
/// next run. Each refusal names one row and costs a request, so this bounds
/// the requests a batch the table keeps refusing can make.
const REFUSALS_PER_BATCH: usize = 16;
/// Rows the table refused before that a run tries again, in one request,
/// after every other write. The least recently refused go first and a row
/// refused again goes to the back, so with `n` such rows each is tried
/// within `n / RETRIES_PER_RUN + 1` runs.
const RETRIES_PER_RUN: usize = 16;
/// How long a run spends on its whole run before it stops, inside its
/// lease, leaving the lease to expire.
pub(super) const RUN_BUDGET: Duration = Duration::from_secs(LEASE.as_secs() / 2);
/// How soon a run that stopped reading early runs again, to resume.
const RESUME_AFTER: Duration = Duration::from_secs(30);

/// Why a run stopped, and what went wrong. The cause names what failed and
/// its class, never source or cell text.
struct RunFailure {
    failure: SyncFailure,
    cause: rootcause::Report,
    /// Whether the next run starts a scan rather than resume this one.
    restart_scan: bool,
}

fn failed(failure: SyncFailure, cause: rootcause::Report) -> RunFailure {
    RunFailure {
        failure,
        cause,
        restart_scan: false,
    }
}

fn repository_failure(cause: rootcause::Report) -> RunFailure {
    failed(SyncFailure::Internal, cause)
}

/// Another worker took the sync over, or it was deleted: stop writing.
fn lease_lost() -> RunFailure {
    failed(
        SyncFailure::Internal,
        rootcause::report!("the run no longer holds the sync's lease"),
    )
}

fn database_failure(error: DatabaseError) -> RunFailure {
    let class = database_error_class(&error);
    let failure = match error {
        DatabaseError::NotFound => SyncFailure::DatabaseUnavailable,
        DatabaseError::Unauthorized => SyncFailure::CreatorLostAccess,
        _ => SyncFailure::Internal,
    };
    failed(
        failure,
        rootcause::report!("writing the synced table failed ({class})"),
    )
}

impl From<SourceError> for RunFailure {
    fn from(error: SourceError) -> Self {
        match error {
            SourceError::Disconnected => failed(
                SyncFailure::SourceDisconnected,
                rootcause::report!("the creator's connection is gone"),
            ),
            SourceError::NotFound => failed(
                SyncFailure::SourceNotFound,
                rootcause::report!("the source is gone or unreadable"),
            ),
            SourceError::RateLimited { .. } => failed(
                SyncFailure::SourceUnavailable,
                rootcause::report!("the source rate limited the run"),
            ),
            SourceError::Unavailable(cause) => failed(SyncFailure::SourceUnavailable, cause),
            SourceError::ResumeRejected => RunFailure {
                restart_scan: true,
                ..failed(
                    SyncFailure::SourceUnavailable,
                    rootcause::report!("the source refused where the read resumed"),
                )
            },
            SourceError::Internal(cause) => failed(SyncFailure::Internal, cause),
        }
    }
}

/// What a run wrote.
#[derive(Debug, Default)]
struct RunCounts {
    inserted: usize,
    updated: usize,
    deleted: usize,
    /// Rows the databases service refused this run.
    refused: usize,
    /// Rows left unwritten: those refused, those a batch left untried
    /// after [`REFUSALS_PER_BATCH`] refusals, and refused-before rows past
    /// [`RETRIES_PER_RUN`].
    skipped: usize,
    /// Whether the run ended a clean scan: the source was read in full.
    complete: bool,
    /// The scan after the run.
    scan: SyncScan,
}

/// The columns a run leaves the sync with, kept as the run changes them so
/// a failed run still records what it did.
struct RunColumns {
    columns: Vec<SyncedColumn>,
    detached: Vec<DetachedColumn>,
}

/// Where a run writes, as whom, and under which lease.
struct Target {
    sync_id: SyncId,
    lease: Uuid,
    database_id: DatabaseId,
    creator: MacroUserIdStr<'static>,
    viewer: Viewer,
    table: TableId,
}

/// A row's cells for every synced column the source still has, cleared
/// where the row has no value, with option ids the column knows. A field
/// the read could not tell for the row is left out, so its cell stays.
fn render(
    item: SourceItem,
    columns: &[&SyncedColumn],
    option_ids: &HashMap<OptionId, OptionId>,
) -> SourceRow {
    let mut values: HashMap<SyncField, CellValue> = item.values.into_iter().collect();
    let cells = columns
        .iter()
        .filter(|column| !item.unknown.contains(&column.field))
        .map(|column| CellWrite {
            column: column.column,
            value: match values.remove(&column.field) {
                Some(CellValue::Options(options)) => CellValue::Options(
                    options
                        .into_iter()
                        .map(|option| match option {
                            OptionRef::Id(id) => {
                                OptionRef::Id(option_ids.get(&id).copied().unwrap_or(id))
                            }
                            OptionRef::Label(label) => OptionRef::Label(label),
                        })
                        .collect(),
                ),
                Some(value) => value,
                None => CellValue::Clear,
            },
        })
        .collect();
    SourceRow {
        external_id: item.external_id,
        cells,
        revision: item.revision,
    }
}

/// The row a refusal names, when one row of the op is at fault.
fn refused_row(error: &DatabaseError, rows: usize) -> Option<usize> {
    match error {
        DatabaseError::InvalidOp(OpRefusal {
            row: Some(row),
            taken: None,
            ..
        }) if *row < rows => Some(*row),
        _ => None,
    }
}

/// Rows of one write, in request order.
enum Pending<'plan> {
    Inserts(Vec<(&'plan RowInsert, RowId)>),
    Updates(Vec<&'plan RowUpdate>),
}

impl Pending<'_> {
    fn len(&self) -> usize {
        match self {
            Pending::Inserts(rows) => rows.len(),
            Pending::Updates(rows) => rows.len(),
        }
    }

    fn op(&self, table: TableId) -> DatabaseOp {
        match self {
            Pending::Inserts(rows) => DatabaseOp::Rows {
                table,
                change: RowsChange::Insert {
                    rows: rows
                        .iter()
                        .map(|(insert, _)| {
                            insert
                                .cells
                                .iter()
                                .filter(|cell| cell.value != CellValue::Clear)
                                .cloned()
                                .collect()
                        })
                        .collect(),
                    ids: Some(rows.iter().map(|(_, id)| *id).collect()),
                },
            },
            Pending::Updates(rows) => DatabaseOp::Rows {
                table,
                change: RowsChange::Update {
                    changes: RowChanges::PerRow {
                        rows: rows
                            .iter()
                            .map(|update| RowChange {
                                row: update.row_id,
                                cells: update.cells.clone(),
                            })
                            .collect(),
                    },
                },
            },
        }
    }

    /// Take out the row at `index`: its source id.
    fn remove(&mut self, index: usize) -> String {
        match self {
            Pending::Inserts(rows) => rows.remove(index).0.external_id.clone(),
            Pending::Updates(rows) => rows.remove(index).external_id.clone(),
        }
    }

    /// Leave every row from `index` on untried: their source ids.
    fn leave_from(&mut self, index: usize) -> Vec<String> {
        match self {
            Pending::Inserts(rows) => rows
                .split_off(index)
                .into_iter()
                .map(|(insert, _)| insert.external_id.clone())
                .collect(),
            Pending::Updates(rows) => rows
                .split_off(index)
                .into_iter()
                .map(|update| update.external_id.clone())
                .collect(),
        }
    }

    fn recorded(&self) -> Vec<WrittenRow> {
        match self {
            Pending::Inserts(rows) => rows
                .iter()
                .map(|(insert, id)| WrittenRow {
                    external_id: insert.external_id.clone(),
                    row_id: *id,
                    fingerprint: insert.fingerprint,
                    revision: insert.revision,
                })
                .collect(),
            Pending::Updates(rows) => rows
                .iter()
                .map(|update| WrittenRow {
                    external_id: update.external_id.clone(),
                    row_id: update.row_id,
                    fingerprint: update.fingerprint,
                    revision: update.revision,
                })
                .collect(),
        }
    }
}

impl<Repository, Tables, Access, Granola, Notion, Team>
    DatabaseSyncsServiceImpl<Repository, Tables, Access, Granola, Notion, Team>
where
    Repository: DatabaseSyncsRepo,
    Tables: SyncTables,
    Access: CreatorAccess,
    Granola: GranolaMeetings,
    Notion: NotionConnections,
    Team: TeamDirectory,
{
    /// Run a claimed sync and record how it went.
    pub(super) async fn run_claimed(&self, claimed: ClaimedSync) -> Result<(), DatabaseSyncError> {
        let sync = claimed.sync;
        let span = tracing::info_span!(
            "database_sync.run",
            sync_id = %sync.id,
            database_id = %sync.database_id,
            table_id = %sync.table_id,
            source = sync.source.kind().as_ref(),
            resumed = claimed.scan.cursor.is_some(),
            scan_generation = tracing::field::Empty,
            inserted = tracing::field::Empty,
            updated = tracing::field::Empty,
            deleted = tracing::field::Empty,
            refused = tracing::field::Empty,
            skipped = tracing::field::Empty,
            skipped_rows = tracing::field::Empty,
            complete = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        crate::trace_context::link(&span, claimed.traceparent.as_deref());
        let mut columns = RunColumns {
            columns: sync.columns.clone(),
            detached: sync.detached_columns.clone(),
        };
        let target_lease = claimed.lease;

        let run = self.run(&sync, target_lease, claimed.scan.clone(), &mut columns);
        let Ok(result) = tokio::time::timeout(RUN_BUDGET, run.instrument(span.clone())).await
        else {
            // The writes so far are recorded; the lease expires and the next
            // run picks up from there.
            span.record("outcome", "timed_out");
            span.in_scope(|| {
                tracing::warn!(
                    sync_id = %sync.id,
                    budget_secs = RUN_BUDGET.as_secs(),
                    "a database sync run ran out of time; its lease will expire"
                );
            });
            return Ok(());
        };
        let finished_run = match result {
            Ok(counts) => {
                span.record("inserted", counts.inserted);
                span.record("updated", counts.updated);
                span.record("deleted", counts.deleted);
                span.record("refused", counts.refused);
                span.record("skipped", counts.skipped);
                span.record("complete", counts.complete);
                span.record("scan_generation", counts.scan.generation);
                FinishedRun {
                    columns: columns.columns,
                    detached_columns: columns.detached,
                    failure: None,
                    read_complete: counts.complete,
                    next_run_in: if counts.scan.cursor.is_some() {
                        RESUME_AFTER
                    } else {
                        cadence(sync.source.kind())
                    },
                    scan: counts.scan,
                }
            }
            Err(run_failure) => {
                span.record("outcome", run_failure.failure.as_ref());
                span.in_scope(|| {
                    tracing::warn!(
                        error = ?run_failure.cause,
                        failure = run_failure.failure.as_ref(),
                        "database sync run failed"
                    );
                });
                FinishedRun {
                    columns: columns.columns,
                    detached_columns: columns.detached,
                    failure: Some(run_failure.failure),
                    read_complete: true,
                    // A failed run read nothing for the scan: the next one
                    // resumes it where the last good part stopped, unless
                    // the source refused that point.
                    scan: if run_failure.restart_scan {
                        SyncScan {
                            cursor: None,
                            ..claimed.scan
                        }
                    } else {
                        claimed.scan
                    },
                    next_run_in: cadence(sync.source.kind()),
                }
            }
        };

        let failed = finished_run.failure.is_some();
        let finished = self
            .repository
            .finish(sync.id, claimed.lease, finished_run)
            .instrument(span.clone())
            .await
            .map_err(DatabaseSyncError::Repository)?;
        // A successful run's outcome is the sync's as stored, counted from
        // its ledger, which earlier parts of a scan add to.
        if let Some(status) = &finished
            && !failed
        {
            match status {
                SyncStatus::Partial { skipped_rows, .. } => {
                    span.record("outcome", "partial");
                    span.record("skipped_rows", skipped_rows);
                }
                SyncStatus::Synced => {
                    span.record("outcome", "synced");
                    span.record("skipped_rows", 0);
                }
                // Not what a successful finish stores.
                SyncStatus::Pending | SyncStatus::Failed { .. } => {}
            }
        }
        if finished.is_none() {
            // A failed run recorded its outcome already.
            if !failed {
                span.record("outcome", "lease_lost");
            }
            span.in_scope(|| {
                tracing::warn!(sync_id = %sync.id, "a database sync run outlived its lease");
            });
        }
        Ok(())
    }

    async fn run(
        &self,
        sync: &DatabaseSync,
        lease: Uuid,
        scan: SyncScan,
        columns: &mut RunColumns,
    ) -> Result<RunCounts, RunFailure> {
        let target = Target {
            sync_id: sync.id,
            lease,
            database_id: sync.database_id,
            creator: sync.created_by.clone(),
            viewer: Viewer {
                user_id: sync.created_by.clone(),
                acting_bot: None,
            },
            table: sync.table_id,
        };
        // Checked before reading the source, and again before every write.
        self.edit_receipt(&target).await?;
        let unavailable = || {
            failed(
                SyncFailure::DatabaseUnavailable,
                rootcause::report!("the database or its synced table is gone"),
            )
        };
        let database = self
            .tables
            .database(sync.database_id)
            .await
            .map_err(database_failure)?
            .ok_or_else(unavailable)?;
        let table = database
            .tables
            .into_iter()
            .find(|table| table.id == sync.table_id)
            .ok_or_else(unavailable)?;

        // A run with no cursor starts a scan, under the generation its claim
        // gave it. One whose cursor the source refuses fails, and the next
        // run starts a scan.
        let mut scan = scan;
        let read = self
            .read_source(&sync.created_by, sync.id, &sync.source, scan.cursor.clone())
            .await?;
        let started_scan = scan.cursor.is_none();
        let ends_scan = read.resume.is_none();
        scan.clean &= read.clean;
        let complete = ends_scan && scan.clean;

        let changes = reconcile(
            sync.table_id,
            &columns.columns,
            &columns.detached,
            &table.columns,
            &read.wanted,
        );
        if !changes.ops.is_empty() {
            self.apply(&target, changes.ops).await?;
        }
        columns.columns = changes.columns;
        columns.detached = changes.detached;

        // A field the source dropped keeps its column and cells, unwritten.
        let wanted_fields: Vec<&SyncField> =
            read.wanted.iter().map(|column| &column.field).collect();
        let written: Vec<&SyncedColumn> = columns
            .columns
            .iter()
            .filter(|column| wanted_fields.contains(&&column.field))
            .collect();
        let read_ids: Vec<String> = read
            .items
            .iter()
            .map(|item| item.external_id.clone())
            .collect();
        let rows: Vec<SourceRow> = read
            .items
            .into_iter()
            .map(|item| render(item, &written, &changes.option_ids))
            .collect();

        let mappings = self
            .repository
            .row_mappings(sync.id)
            .await
            .map_err(repository_failure)?;
        let mapped: Vec<RowId> = mappings.iter().map(|mapping| mapping.row_id).collect();
        let present = self
            .tables
            .existing_rows(sync.database_id, sync.table_id, &mapped)
            .await
            .map_err(database_failure)?;
        let planned = plan(
            &mappings,
            &present,
            rows,
            complete.then_some(scan.generation),
        );

        let mut counts = RunCounts {
            complete,
            scan: SyncScan {
                cursor: read.resume,
                ..scan.clone()
            },
            ..RunCounts::default()
        };
        for batch in planned.inserts.chunks(BATCH) {
            let rows = self.reserve(&target, batch.iter()).await?;
            self.write(&target, rows, &mut counts).await?;
        }
        for batch in planned.updates.chunks(BATCH) {
            self.write(
                &target,
                Pending::Updates(batch.iter().collect()),
                &mut counts,
            )
            .await?;
        }
        for batch in planned.deletes.chunks(BATCH) {
            self.delete_batch(&target, batch, &mut counts).await?;
        }

        // Rows the table refused before go last, and only some of them.
        let tried = planned.retries.len().min(RETRIES_PER_RUN);
        counts.skipped += planned.retries.len() - tried;
        let (retry_inserts, retry_updates): (Vec<_>, Vec<_>) = planned.retries[..tried]
            .iter()
            .partition(|retry| matches!(retry, RowRetry::Insert(_)));
        let retry_inserts: Vec<&RowInsert> = retry_inserts
            .into_iter()
            .filter_map(|retry| match retry {
                RowRetry::Insert(insert) => Some(insert),
                RowRetry::Update(_) => None,
            })
            .collect();
        let retry_updates: Vec<&RowUpdate> = retry_updates
            .into_iter()
            .filter_map(|retry| match retry {
                RowRetry::Update(update) => Some(update),
                RowRetry::Insert(_) => None,
            })
            .collect();
        if !retry_inserts.is_empty() {
            let rows = self.reserve(&target, retry_inserts.into_iter()).await?;
            self.write(&target, rows, &mut counts).await?;
        }
        if !retry_updates.is_empty() {
            self.write(&target, Pending::Updates(retry_updates), &mut counts)
                .await?;
        }

        // Rows the table holds as the source has them, whose ledger entry is
        // behind (refused or deferred before, or read at a newer revision):
        // settled, so they count as written and an older read later changes
        // nothing.
        for settled in planned.settled.chunks(BATCH) {
            self.fenced(
                self.repository
                    .settle_rows(target.sync_id, target.lease, settled)
                    .await,
            )?;
        }

        // A scan that spans runs remembers which rows each part read, so the
        // part that ends it deletes only rows no part read.
        if !(started_scan && ends_scan) {
            for ids in read_ids.chunks(BATCH) {
                self.fenced(
                    self.repository
                        .mark_seen(target.sync_id, target.lease, scan.generation, ids)
                        .await,
                )?;
            }
        }
        Ok(counts)
    }

    /// Apply ops to the synced table while the run holds its lease.
    async fn apply(&self, target: &Target, ops: Vec<DatabaseOp>) -> Result<(), RunFailure> {
        self.try_apply(target, ops, &[])
            .await?
            .map_err(database_failure)
    }

    /// The creator's edit access, resolved now: a creator who lost it
    /// stops the run before its next write.
    async fn edit_receipt(
        &self,
        target: &Target,
    ) -> Result<
        entity_access::domain::models::EntityAccessReceipt<
            entity_access::domain::models::EditAccessLevel,
        >,
        RunFailure,
    > {
        self.access
            .edit_receipt(&target.creator, target.database_id)
            .await
            .map_err(repository_failure)?
            .ok_or_else(|| {
                failed(
                    SyncFailure::CreatorLostAccess,
                    rootcause::report!("the sync's creator can no longer edit the database"),
                )
            })
    }

    /// Apply ops as the creator, with their access resolved for this write,
    /// in one transaction with the lease check and the ledger record of
    /// `written`, keeping the databases service's answer for the caller to
    /// read.
    async fn try_apply(
        &self,
        target: &Target,
        ops: Vec<DatabaseOp>,
        written: &[WrittenRow],
    ) -> Result<Result<(), DatabaseError>, RunFailure> {
        let receipt = self.edit_receipt(target).await?;
        let applied = self
            .tables
            .apply_fenced(
                receipt,
                target.viewer.clone(),
                ops,
                SyncFence {
                    sync_id: target.sync_id,
                    lease: target.lease,
                    written,
                },
            )
            .await;
        match applied {
            Err(DatabaseError::SyncLeaseLost) => Err(lease_lost()),
            applied => Ok(applied.map(|_| ())),
        }
    }

    /// A fenced repository write's answer: lost leases stop the run.
    fn fenced(&self, held: Result<bool, rootcause::Report>) -> Result<(), RunFailure> {
        match held {
            Ok(true) => Ok(()),
            Ok(false) => Err(lease_lost()),
            Err(cause) => Err(repository_failure(cause)),
        }
    }

    /// Reserve ids for inserts about to be sent, reusing those an earlier,
    /// unfinished insert reserved.
    async fn reserve<'plan>(
        &self,
        target: &Target,
        inserts: impl Iterator<Item = &'plan RowInsert>,
    ) -> Result<Pending<'plan>, RunFailure> {
        let rows: Vec<(&RowInsert, RowId)> = inserts
            .map(|insert| (insert, insert.row_id.unwrap_or_else(RowId::new)))
            .collect();
        let reserved: Vec<(String, RowId)> = rows
            .iter()
            .map(|(insert, id)| (insert.external_id.clone(), *id))
            .collect();
        self.fenced(
            self.repository
                .reserve_rows(target.sync_id, target.lease, &reserved)
                .await,
        )?;
        Ok(Pending::Inserts(rows))
    }

    /// Write rows, recording them in the same transaction. A row the
    /// databases service refuses
    /// is taken out and marked refused, and the rest are sent again; after
    /// [`REFUSALS_PER_BATCH`] refusals the rows not yet written wait for the
    /// next run. A refused insert keeps its reserved id.
    async fn write(
        &self,
        target: &Target,
        mut rows: Pending<'_>,
        counts: &mut RunCounts,
    ) -> Result<(), RunFailure> {
        let mut refusals = 0;
        let mut recorded = Vec::new();
        while rows.len() > 0 {
            let op = rows.op(target.table);
            let written = rows.recorded();
            let error = match self.try_apply(target, vec![op], &written).await? {
                Ok(()) => {
                    recorded = written;
                    break;
                }
                Err(error) => error,
            };
            let Some(index) = refused_row(&error, rows.len()) else {
                return Err(database_failure(error));
            };
            let external_id = rows.remove(index);
            self.fenced(
                self.repository
                    .park_rows(
                        target.sync_id,
                        target.lease,
                        std::slice::from_ref(&external_id),
                    )
                    .await,
            )?;
            counts.refused += 1;
            counts.skipped += 1;
            refusals += 1;
            if refusals >= REFUSALS_PER_BATCH {
                // The table checks rows in order, so those before the refused
                // one passed; the rest wait for the next run, counted until
                // written.
                let deferred = rows.leave_from(index);
                if !deferred.is_empty() {
                    counts.skipped += deferred.len();
                    self.fenced(
                        self.repository
                            .defer_rows(target.sync_id, target.lease, &deferred)
                            .await,
                    )?;
                }
            }
        }

        if recorded.is_empty() {
            return Ok(());
        }
        match rows {
            Pending::Inserts(_) => counts.inserted += recorded.len(),
            Pending::Updates(_) => counts.updated += recorded.len(),
        }
        Ok(())
    }

    /// Remove the rows of source rows that are gone, then forget them.
    async fn delete_batch(
        &self,
        target: &Target,
        batch: &[RowDelete],
        counts: &mut RunCounts,
    ) -> Result<(), RunFailure> {
        let rows: Vec<RowId> = batch.iter().filter_map(|delete| delete.row_id).collect();
        if !rows.is_empty() {
            let op = DatabaseOp::Rows {
                table: target.table,
                change: RowsChange::Delete { rows: rows.clone() },
            };
            self.apply(target, vec![op]).await?;
        }

        let forgotten: Vec<String> = batch
            .iter()
            .map(|delete| delete.external_id.clone())
            .collect();
        self.fenced(
            self.repository
                .forget_rows(target.sync_id, target.lease, &forgotten)
                .await,
        )?;
        counts.deleted += rows.len();
        Ok(())
    }
}
