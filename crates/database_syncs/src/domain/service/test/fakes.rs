//! In-memory stand-ins for the service's ports, recording what was written.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use call::domain::imports::ImportedCallRecord;
use chrono::{DateTime, TimeZone, Utc};
use databases::domain::models::{DatabaseError, OpRefusal, Viewer};
use databases::domain::ports::CreatorAccess;
use entity_access::domain::models::{EditAccessLevel, EntityAccessReceipt, EntityType};
use import_notion::domain::model::{
    CutReferences, NotionDataSource, NotionId, NotionPage, NotionUser, PageMarkdown, Paged,
    ReferenceKind, RowsNext, RowsPage, SearchHit, SearchObject,
};
use import_notion::domain::ports::{NotionApi, NotionConnections, NotionError};
use import_notion::domain::views::{NotionView, ViewScope};
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{
    CellValue, CellWrite, ColumnChange, DatabaseId, DatabaseOp, NewColumn, OpResult, RowChanges,
    RowId, RowsChange, RowsResult, TableChange, TableId, TableResult, TableVersion,
};
use uuid::Uuid;

use crate::domain::columns::TableColumn;
use crate::domain::models::{
    ClaimedSync, DatabaseSync, FinishedClaim, FinishedRun, NewSyncRecord, SourceClaim, SourceKind,
    SyncId, SyncScan, SyncSource, SyncStatus,
};
use crate::domain::plan::RowMapping;
use crate::domain::ports::{
    DatabaseSyncsRepo, GranolaMeetings, SyncDatabase, SyncFence, SyncTable, SyncTables,
    TeamDirectory, WrittenRow,
};

/// The lease every fake claim hands out.
pub(crate) const LEASE: Uuid = Uuid::from_u128(77);

/// Something a test runs at a chosen point of a run, such as another
/// worker taking the sync over.
pub(crate) struct Hook(pub(crate) Box<dyn FnOnce() + Send>);

impl std::fmt::Debug for Hook {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Hook")
    }
}

/// A cell value the fake databases service refuses.
pub(crate) const REFUSED: &str = "refused by the databases service";

/// A create's claim: its sync id, database, source, and owner (Granola's
/// creator).
pub(crate) type FakeClaim = (SyncId, DatabaseId, SyncSource, Option<String>);

/// Syncs, the rows they wrote, and every run's end.
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeRepo {
    pub(crate) syncs: Arc<Mutex<Vec<DatabaseSync>>>,
    pub(crate) due: Arc<Mutex<Vec<SyncId>>>,
    pub(crate) rows: Arc<Mutex<Vec<(SyncId, RowMapping)>>>,
    pub(crate) finished: Arc<Mutex<Vec<FinishedRun>>>,
    /// The lease each sync is held under.
    pub(crate) leases: Arc<Mutex<HashMap<SyncId, Uuid>>>,
    /// Where each sync's scan stands.
    pub(crate) scans: Arc<Mutex<HashMap<SyncId, SyncScan>>>,
    /// The cursor each claim handed its run.
    pub(crate) claimed_cursors: Arc<Mutex<Vec<Option<String>>>>,
    /// Ids of deleted syncs, never stored again.
    pub(crate) tombstones: Arc<Mutex<HashSet<SyncId>>>,
    /// A sync another attempt stores under the same id just before this
    /// one does.
    pub(crate) racing_sync: Arc<Mutex<Option<NewSyncRecord>>>,
    /// Creates claimed and not yet stored: id, database, source, and owner
    /// (Granola's creator).
    pub(crate) claims: Arc<Mutex<Vec<FakeClaim>>>,
    /// Fails the next finished claim before it stores anything, as a process
    /// stop after the table commits would.
    pub(crate) fail_next_finish: Arc<Mutex<bool>>,
    /// Times rows were refused at, one second apart.
    pub(crate) clock: Arc<Mutex<i64>>,
}

impl FakeRepo {
    pub(crate) fn held(&self, sync_id: SyncId, lease: Uuid) -> bool {
        let exists = self
            .syncs
            .lock()
            .unwrap()
            .iter()
            .any(|sync| sync.id == sync_id);
        exists && self.leases.lock().unwrap().get(&sync_id) == Some(&lease)
    }

    fn tick(&self) -> DateTime<Utc> {
        let mut clock = self.clock.lock().unwrap();
        *clock += 1;
        Utc.with_ymd_and_hms(2026, 11, 6, 9, 0, 0).unwrap() + chrono::Duration::seconds(*clock)
    }

    /// Record rows as written, as the fenced write does in its
    /// transaction; a revision only moves forward.
    pub(crate) fn record(&self, sync_id: SyncId, rows: &[WrittenRow]) {
        let mut stored = self.rows.lock().unwrap();
        for row in rows {
            let earlier = stored
                .iter()
                .find(|(owner, mapping)| {
                    *owner == sync_id && mapping.external_id == row.external_id
                })
                .map(|(_, mapping)| (mapping.seen_generation, mapping.revision));
            stored.retain(|(owner, mapping)| {
                !(*owner == sync_id && mapping.external_id == row.external_id)
            });
            let (seen_generation, revision) = earlier.unwrap_or((0, None));
            stored.push((
                sync_id,
                RowMapping {
                    external_id: row.external_id.clone(),
                    row_id: row.row_id,
                    fingerprint: Some(row.fingerprint),
                    refused_at: None,
                    revision: revision.max(row.revision),
                    seen_generation,
                    deferred: false,
                },
            ));
        }
    }

    fn live_source_sync(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
    ) -> Option<DatabaseSync> {
        let granola = matches!(source, SyncSource::GranolaMeetings);
        self.syncs
            .lock()
            .unwrap()
            .iter()
            .find(|sync| {
                sync.database_id == database_id
                    && &sync.source == source
                    && (!granola || &sync.created_by == creator)
            })
            .cloned()
    }

    fn store(&self, sync: NewSyncRecord) {
        let mut syncs = self.syncs.lock().unwrap();
        if syncs.iter().any(|stored| stored.id == sync.id)
            || self.tombstones.lock().unwrap().contains(&sync.id)
        {
            return;
        }
        syncs.push(DatabaseSync {
            id: sync.id,
            database_id: sync.database_id,
            table_id: sync.table_id,
            created_by: sync.created_by,
            source: sync.source,
            columns: sync.columns,
            detached_columns: vec![],
            status: SyncStatus::Pending,
            last_synced_at: None,
            created_at: Utc.with_ymd_and_hms(2026, 11, 6, 9, 0, 0).unwrap(),
        });
        self.due.lock().unwrap().push(sync.id);
    }
}

impl DatabaseSyncsRepo for FakeRepo {
    async fn sync(&self, sync_id: SyncId) -> Result<Option<DatabaseSync>, rootcause::Report> {
        Ok(self
            .syncs
            .lock()
            .unwrap()
            .iter()
            .find(|sync| sync.id == sync_id)
            .cloned())
    }

    async fn source_sync(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
    ) -> Result<Option<DatabaseSync>, rootcause::Report> {
        Ok(self.live_source_sync(database_id, source, creator))
    }

    async fn claim_source(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
        sync_id: SyncId,
    ) -> Result<SourceClaim, rootcause::Report> {
        if let Some(live) = self.live_source_sync(database_id, source, creator) {
            return Ok(SourceClaim::Live(live));
        }
        let owner = matches!(source, SyncSource::GranolaMeetings).then(|| creator.to_string());
        let mut claims = self.claims.lock().unwrap();
        let slot =
            |claim: &&FakeClaim| claim.1 == database_id && &claim.2 == source && claim.3 == owner;
        if let Some(pending) = claims.iter().find(slot) {
            return Ok(SourceClaim::Pending(pending.0));
        }
        if self.tombstones.lock().unwrap().contains(&sync_id)
            || claims.iter().any(|claim| claim.0 == sync_id)
        {
            return Ok(SourceClaim::IdTaken);
        }
        claims.push((sync_id, database_id, source.clone(), owner));
        Ok(SourceClaim::Pending(sync_id))
    }

    async fn finish_claim(&self, sync: NewSyncRecord) -> Result<FinishedClaim, rootcause::Report> {
        if std::mem::take(&mut *self.fail_next_finish.lock().unwrap()) {
            return Err(rootcause::report!("the process stopped"));
        }
        if let Some(racing) = self.racing_sync.lock().unwrap().take() {
            self.store(racing);
        }
        let live = self.live_source_sync(sync.database_id, &sync.source, &sync.created_by);
        let mut claims = self.claims.lock().unwrap();
        let claimed = claims.iter().any(|claim| {
            claim.0 == sync.id && claim.1 == sync.database_id && claim.2 == sync.source
        });
        claims.retain(|claim| claim.0 != sync.id);
        drop(claims);
        if let Some(live) = live {
            return Ok(FinishedClaim::Live(live));
        }
        let taken = self
            .syncs
            .lock()
            .unwrap()
            .iter()
            .any(|stored| stored.id == sync.id);
        if !claimed || taken || self.tombstones.lock().unwrap().contains(&sync.id) {
            return Ok(FinishedClaim::Ended);
        }
        let id = sync.id;
        self.store(sync);
        Ok(FinishedClaim::Stored(
            self.syncs
                .lock()
                .unwrap()
                .iter()
                .find(|stored| stored.id == id)
                .cloned()
                .expect("stored"),
        ))
    }

    async fn database_syncs(
        &self,
        database_id: DatabaseId,
    ) -> Result<Vec<DatabaseSync>, rootcause::Report> {
        Ok(self
            .syncs
            .lock()
            .unwrap()
            .iter()
            .filter(|sync| sync.database_id == database_id)
            .cloned()
            .collect())
    }

    async fn delete_sync(
        &self,
        database_id: DatabaseId,
        sync_id: SyncId,
    ) -> Result<bool, rootcause::Report> {
        let mut syncs = self.syncs.lock().unwrap();
        let before = syncs.len();
        syncs.retain(|sync| !(sync.database_id == database_id && sync.id == sync_id));
        let mut claims = self.claims.lock().unwrap();
        let claimed = claims.len();
        claims.retain(|claim| !(claim.0 == sync_id && claim.1 == database_id));
        let deleted = syncs.len() != before || claims.len() != claimed;
        if deleted {
            self.tombstones.lock().unwrap().insert(sync_id);
        }
        Ok(deleted)
    }

    async fn mark_due(
        &self,
        database_id: DatabaseId,
        sync_id: SyncId,
    ) -> Result<bool, rootcause::Report> {
        let exists = self
            .syncs
            .lock()
            .unwrap()
            .iter()
            .any(|sync| sync.database_id == database_id && sync.id == sync_id);
        if exists {
            self.due.lock().unwrap().push(sync_id);
        }
        Ok(exists)
    }

    async fn mark_source_due(
        &self,
        created_by: &MacroUserIdStr<'static>,
        kind: SourceKind,
    ) -> Result<(), rootcause::Report> {
        let marked: Vec<SyncId> = self
            .syncs
            .lock()
            .unwrap()
            .iter()
            .filter(|sync| &sync.created_by == created_by && sync.source.kind() == kind)
            .map(|sync| sync.id)
            .collect();
        self.due.lock().unwrap().extend(marked);
        Ok(())
    }

    async fn claim_due(
        &self,
        _lease_for: std::time::Duration,
    ) -> Result<Option<ClaimedSync>, rootcause::Report> {
        let mut due = self.due.lock().unwrap();
        if due.is_empty() {
            return Ok(None);
        }
        let sync_id = due.remove(0);
        let sync = self
            .syncs
            .lock()
            .unwrap()
            .iter()
            .find(|sync| sync.id == sync_id)
            .cloned();
        let Some(sync) = sync else {
            return Ok(None);
        };
        self.leases.lock().unwrap().insert(sync_id, LEASE);
        let mut scans = self.scans.lock().unwrap();
        let scan = scans.entry(sync_id).or_insert(SyncScan {
            generation: 0,
            clean: true,
            cursor: None,
        });
        // A run with nowhere to resume starts a scan of its own.
        if scan.cursor.is_none() {
            scan.generation += 1;
            scan.clean = true;
        }
        let scan = scan.clone();
        drop(scans);
        self.claimed_cursors
            .lock()
            .unwrap()
            .push(scan.cursor.clone());
        Ok(Some(ClaimedSync {
            sync,
            lease: LEASE,
            scan,
            traceparent: None,
        }))
    }

    async fn row_mappings(&self, sync_id: SyncId) -> Result<Vec<RowMapping>, rootcause::Report> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|(owner, _)| *owner == sync_id)
            .map(|(_, mapping)| mapping.clone())
            .collect())
    }

    async fn reserve_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        rows: &[(String, RowId)],
    ) -> Result<bool, rootcause::Report> {
        if !self.held(sync_id, lease) {
            return Ok(false);
        }
        let mut stored = self.rows.lock().unwrap();
        for (external_id, row_id) in rows {
            let refused_at = stored
                .iter()
                .find(|(owner, mapping)| *owner == sync_id && &mapping.external_id == external_id)
                .and_then(|(_, mapping)| mapping.refused_at);
            stored.retain(|(owner, mapping)| {
                !(*owner == sync_id && &mapping.external_id == external_id)
            });
            stored.push((
                sync_id,
                RowMapping {
                    external_id: external_id.clone(),
                    row_id: *row_id,
                    fingerprint: None,
                    refused_at,
                    revision: None,
                    seen_generation: 0,
                    deferred: false,
                },
            ));
        }
        Ok(true)
    }

    async fn settle_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        rows: &[(String, Option<DateTime<Utc>>)],
    ) -> Result<bool, rootcause::Report> {
        if !self.held(sync_id, lease) {
            return Ok(false);
        }
        for (owner, mapping) in self.rows.lock().unwrap().iter_mut() {
            if let Some((_, revision)) = rows
                .iter()
                .find(|(external_id, _)| *owner == sync_id && *external_id == mapping.external_id)
            {
                mapping.refused_at = None;
                mapping.deferred = false;
                mapping.revision = mapping.revision.max(*revision);
            }
        }
        Ok(true)
    }

    async fn defer_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        external_ids: &[String],
    ) -> Result<bool, rootcause::Report> {
        if !self.held(sync_id, lease) {
            return Ok(false);
        }
        for (owner, mapping) in self.rows.lock().unwrap().iter_mut() {
            if *owner == sync_id && external_ids.contains(&mapping.external_id) {
                mapping.deferred = true;
            }
        }
        Ok(true)
    }

    async fn mark_seen(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        generation: i64,
        external_ids: &[String],
    ) -> Result<bool, rootcause::Report> {
        if !self.held(sync_id, lease) {
            return Ok(false);
        }
        for (owner, mapping) in self.rows.lock().unwrap().iter_mut() {
            if *owner == sync_id && external_ids.contains(&mapping.external_id) {
                mapping.seen_generation = generation;
            }
        }
        Ok(true)
    }

    async fn park_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        external_ids: &[String],
    ) -> Result<bool, rootcause::Report> {
        if !self.held(sync_id, lease) {
            return Ok(false);
        }
        let now = self.tick();
        for (owner, mapping) in self.rows.lock().unwrap().iter_mut() {
            if *owner == sync_id && external_ids.contains(&mapping.external_id) {
                mapping.refused_at = Some(now);
            }
        }
        Ok(true)
    }

    async fn forget_rows(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        external_ids: &[String],
    ) -> Result<bool, rootcause::Report> {
        if !self.held(sync_id, lease) {
            return Ok(false);
        }
        self.rows.lock().unwrap().retain(|(owner, mapping)| {
            !(*owner == sync_id && external_ids.contains(&mapping.external_id))
        });
        Ok(true)
    }

    async fn finish(
        &self,
        sync_id: SyncId,
        lease: Uuid,
        run: FinishedRun,
    ) -> Result<Option<SyncStatus>, rootcause::Report> {
        if !self.held(sync_id, lease) {
            return Ok(None);
        }
        self.leases.lock().unwrap().remove(&sync_id);
        if run.scan.cursor.is_some() {
            self.due.lock().unwrap().push(sync_id);
        }
        self.scans.lock().unwrap().insert(sync_id, run.scan.clone());
        let mut syncs = self.syncs.lock().unwrap();
        if let Some(sync) = syncs.iter_mut().find(|sync| sync.id == sync_id) {
            sync.columns = run.columns.clone();
            sync.detached_columns = run.detached_columns.clone();
            // What the ledger still lacks, as the store counts it.
            let skipped_rows = self
                .rows
                .lock()
                .unwrap()
                .iter()
                .filter(|(owner, mapping)| {
                    *owner == sync_id
                        && (mapping.refused_at.is_some()
                            || mapping.fingerprint.is_none()
                            || mapping.deferred)
                })
                .count() as u32;
            sync.status = match run.failure {
                Some(failure) => SyncStatus::Failed { failure },
                None if skipped_rows == 0 && run.read_complete => SyncStatus::Synced,
                None => SyncStatus::Partial {
                    skipped_rows,
                    read_complete: run.read_complete,
                },
            };
        }
        let status = syncs
            .iter()
            .find(|sync| sync.id == sync_id)
            .map(|sync| sync.status);
        self.finished.lock().unwrap().push(run);
        Ok(status)
    }
}

/// Rows by id, each with its table and cells.
type StoredRows = HashMap<RowId, (TableId, Vec<CellWrite>)>;

/// A databases service in memory: tables with typed columns, rows by id,
/// and every batch it applied.
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeTables {
    pub(crate) databases: Arc<Mutex<HashMap<DatabaseId, Vec<SyncTable>>>>,
    pub(crate) rows: Arc<Mutex<StoredRows>>,
    pub(crate) batches: Arc<Mutex<Vec<Vec<DatabaseOp>>>>,
    /// How many requests it refused for one row.
    pub(crate) refusals: Arc<Mutex<usize>>,
    /// The syncs whose lease a fenced write checks, and whose ledger it
    /// records in.
    pub(crate) ledger: Arc<Mutex<Option<FakeRepo>>>,
    /// Runs once, after the next batch is applied.
    pub(crate) after_apply: Arc<Mutex<Option<Hook>>>,
    /// Fails the next batch, as a process stop would.
    pub(crate) fail_next_apply: Arc<Mutex<bool>>,
    /// Refuses this many table creates, as when another table took the
    /// name first; the refusal quotes the name.
    pub(crate) taken_names: Arc<Mutex<usize>>,
    /// Holds the next batch, as a slow write would: says when it is
    /// reached, then waits to be released.
    pub(crate) hold_next_apply: Arc<Mutex<Option<HeldApply>>>,
}

/// Where [`FakeTables::hold_next_apply`] stops a batch.
#[derive(Debug, Clone, Default)]
pub(crate) struct HeldApply {
    pub(crate) reached: Arc<tokio::sync::Notify>,
    pub(crate) release: Arc<tokio::sync::Notify>,
}

impl FakeTables {
    /// The rows of a table, by id.
    pub(crate) fn table_rows(&self, table: TableId) -> HashMap<RowId, Vec<CellWrite>> {
        self.rows
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, (owner, _))| *owner == table)
            .map(|(id, (_, cells))| (*id, cells.clone()))
            .collect()
    }

    fn apply_op(
        &self,
        database_id: DatabaseId,
        index: usize,
        op: &DatabaseOp,
    ) -> Result<OpResult, DatabaseError> {
        let mut databases = self.databases.lock().unwrap();
        let tables = databases
            .get_mut(&database_id)
            .ok_or(DatabaseError::NotFound)?;
        let version = TableVersion(1);
        let refuse = |row: Option<usize>, reason: &str| {
            DatabaseError::InvalidOp(OpRefusal {
                op: index,
                row,
                column: None,
                taken: None,
                reason: reason.to_string(),
            })
        };
        match op {
            DatabaseOp::Table { table, change } => match change {
                TableChange::Create { name } => {
                    let mut taken = self.taken_names.lock().unwrap();
                    if *taken > 0 {
                        *taken -= 1;
                        return Err(refuse(None, &format!("a table named {name} exists")));
                    }
                    drop(taken);
                    // As the databases service refuses an id in use.
                    if tables.iter().any(|existing| existing.id == *table) {
                        return Err(refuse(None, "a table with this id exists"));
                    }
                    tables.push(SyncTable {
                        id: *table,
                        name: name.clone(),
                        columns: vec![],
                    });
                    Ok(OpResult::Table {
                        table: *table,
                        table_version: Some(version),
                        change: TableResult::Created,
                    })
                }
                TableChange::Delete => {
                    tables.retain(|existing| existing.id != *table);
                    Ok(OpResult::Table {
                        table: *table,
                        table_version: None,
                        change: TableResult::Deleted,
                    })
                }
                other => Err(refuse(None, &format!("not faked: {other:?}"))),
            },
            DatabaseOp::Column {
                table,
                column,
                change,
            } => {
                let table_entry = tables
                    .iter_mut()
                    .find(|existing| existing.id == *table)
                    .ok_or(DatabaseError::NotFound)?;
                match change {
                    ColumnChange::Create {
                        definition:
                            NewColumn::New {
                                name,
                                kind,
                                options,
                                ..
                            },
                        ..
                    } => {
                        table_entry.columns.push(TableColumn {
                            id: *column,
                            name: name.clone(),
                            kind: Some(*kind),
                            options: options
                                .iter()
                                .map(|option| (option.id, option.label.clone()))
                                .collect(),
                        });
                    }
                    ColumnChange::AddOptions { options } => {
                        let column_entry = table_entry
                            .columns
                            .iter_mut()
                            .find(|existing| existing.id == *column)
                            .ok_or(DatabaseError::NotFound)?;
                        column_entry.options.extend(
                            options
                                .iter()
                                .map(|option| (option.id, option.label.clone())),
                        );
                    }
                    other => return Err(refuse(None, &format!("not faked: {other:?}"))),
                }
                Ok(OpResult::Column {
                    table: *table,
                    column: *column,
                    table_version: version,
                    change: models_databases::ColumnResult::Created,
                })
            }
            DatabaseOp::Rows { table, change } => {
                let mut rows = self.rows.lock().unwrap();
                let refused = |cells: &[CellWrite]| {
                    cells
                        .iter()
                        .any(|cell| cell.value == CellValue::Text(REFUSED.to_string()))
                };
                let result = match change {
                    RowsChange::Insert { rows: new, ids } => {
                        let ids = ids.clone().unwrap_or_default();
                        for (row, cells) in new.iter().enumerate() {
                            if refused(cells) {
                                return Err(refuse(Some(row), "the cell does not fit"));
                            }
                        }
                        for (id, cells) in ids.iter().zip(new) {
                            rows.insert(*id, (*table, cells.clone()));
                        }
                        RowsResult::Inserted { rows: ids }
                    }
                    RowsChange::Update {
                        changes: RowChanges::PerRow { rows: changed },
                    } => {
                        for (row, change) in changed.iter().enumerate() {
                            if refused(&change.cells) {
                                return Err(refuse(Some(row), "the cell does not fit"));
                            }
                            if !rows.contains_key(&change.row) {
                                return Err(DatabaseError::NotFound);
                            }
                        }
                        for change in changed {
                            let stored = &mut rows.get_mut(&change.row).unwrap().1;
                            for cell in &change.cells {
                                stored.retain(|existing| existing.column != cell.column);
                                if cell.value != CellValue::Clear {
                                    stored.push(cell.clone());
                                }
                            }
                        }
                        RowsResult::Updated {
                            affected: changed.len() as u32,
                        }
                    }
                    RowsChange::Delete { rows: removed } => {
                        for row in removed {
                            rows.remove(row);
                        }
                        RowsResult::Deleted {
                            affected: removed.len() as u32,
                        }
                    }
                    other => return Err(refuse(None, &format!("not faked: {other:?}"))),
                };
                Ok(OpResult::Rows {
                    table: *table,
                    table_version: version,
                    change: result,
                })
            }
            other => Err(refuse(None, &format!("not faked: {other:?}"))),
        }
    }
}

impl SyncTables for FakeTables {
    async fn database(
        &self,
        database_id: DatabaseId,
    ) -> Result<Option<SyncDatabase>, DatabaseError> {
        Ok(self
            .databases
            .lock()
            .unwrap()
            .get(&database_id)
            .map(|tables| SyncDatabase {
                tables: tables.clone(),
            }))
    }

    async fn existing_rows(
        &self,
        _database_id: DatabaseId,
        table_id: TableId,
        rows: &[RowId],
    ) -> Result<HashSet<RowId>, DatabaseError> {
        let stored = self.rows.lock().unwrap();
        Ok(rows
            .iter()
            .filter(|row| matches!(stored.get(row), Some((table, _)) if *table == table_id))
            .copied()
            .collect())
    }

    async fn apply_claimed(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        _viewer: Viewer,
        ops: Vec<DatabaseOp>,
        claim: SyncId,
    ) -> Result<Vec<OpResult>, DatabaseError> {
        self.hold().await;
        let ledger = self.ledger.lock().unwrap().clone().expect("a ledger");
        if !ledger
            .claims
            .lock()
            .unwrap()
            .iter()
            .any(|held| held.0 == claim)
        {
            return Err(DatabaseError::SyncLeaseLost);
        }
        self.write(&receipt, ops)
    }

    async fn apply_fenced(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        _viewer: Viewer,
        ops: Vec<DatabaseOp>,
        fence: SyncFence<'_>,
    ) -> Result<Vec<OpResult>, DatabaseError> {
        self.hold().await;
        let ledger = self.ledger.lock().unwrap().clone().expect("a ledger");
        if !ledger.held(fence.sync_id, fence.lease) {
            return Err(DatabaseError::SyncLeaseLost);
        }
        let applied = self.write(&receipt, ops)?;
        ledger.record(fence.sync_id, fence.written);
        Ok(applied)
    }
}

impl FakeTables {
    /// Wait here when [`FakeTables::hold_next_apply`] says so.
    async fn hold(&self) {
        let held = self.hold_next_apply.lock().unwrap().take();
        if let Some(held) = held {
            held.reached.notify_one();
            held.release.notified().await;
        }
    }

    /// Apply a batch, all or none.
    fn write(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
        ops: Vec<DatabaseOp>,
    ) -> Result<Vec<OpResult>, DatabaseError> {
        let database_id: DatabaseId = receipt.entity().entity_id.parse().unwrap();
        if std::mem::take(&mut *self.fail_next_apply.lock().unwrap()) {
            return Err(DatabaseError::Repo(rootcause::report!(
                "the process stopped"
            )));
        }
        // All or nothing: apply to copies, keep them only when every op fits.
        let saved_databases = self.databases.lock().unwrap().clone();
        let saved_rows = self.rows.lock().unwrap().clone();
        let mut results = Vec::new();
        for (index, op) in ops.iter().enumerate() {
            match self.apply_op(database_id, index, op) {
                Ok(result) => results.push(result),
                Err(error) => {
                    if matches!(&error, DatabaseError::InvalidOp(refusal) if refusal.row.is_some())
                    {
                        *self.refusals.lock().unwrap() += 1;
                    }
                    *self.databases.lock().unwrap() = saved_databases;
                    *self.rows.lock().unwrap() = saved_rows;
                    return Err(error);
                }
            }
        }
        self.batches.lock().unwrap().push(ops);
        let hook = self.after_apply.lock().unwrap().take();
        if let Some(Hook(hook)) = hook {
            hook();
        }
        Ok(results)
    }
}

/// Who can edit which database.
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeAccess {
    pub(crate) editors: Arc<Mutex<Vec<(String, DatabaseId)>>>,
}

impl CreatorAccess for FakeAccess {
    async fn edit_receipt(
        &self,
        user_id: &MacroUserIdStr<'static>,
        database_id: DatabaseId,
    ) -> Result<Option<EntityAccessReceipt<EditAccessLevel>>, rootcause::Report> {
        let can_edit = self
            .editors
            .lock()
            .unwrap()
            .contains(&(user_id.to_string(), database_id));
        Ok(can_edit.then(|| {
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                user_id.clone(),
                &database_id.to_string(),
                EntityType::Database,
            )
        }))
    }
}

/// One user's Granola meetings.
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeGranola {
    pub(crate) connected: bool,
    pub(crate) meetings: Arc<Mutex<Vec<ImportedCallRecord>>>,
    /// Runs once, while the next read is in flight.
    pub(crate) during_read: Arc<Mutex<Option<Hook>>>,
}

impl GranolaMeetings for FakeGranola {
    async fn connected(&self, _user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        Ok(self.connected)
    }

    async fn meetings(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ImportedCallRecord>, rootcause::Report> {
        let hook = self.during_read.lock().unwrap().take();
        if let Some(Hook(hook)) = hook {
            hook();
        }
        Ok(self.meetings.lock().unwrap().clone())
    }
}

/// One Notion workspace: a data source, its rows, and its people.
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeNotion {
    pub(crate) connected: bool,
    pub(crate) source: Arc<Mutex<Option<NotionDataSource>>>,
    pub(crate) rows: Arc<Mutex<Vec<NotionPage>>>,
    /// Whether the row query is cut off at Notion's cap.
    pub(crate) truncated: Arc<Mutex<bool>>,
    /// Rows the query lists but cannot read.
    pub(crate) unread: Arc<Mutex<usize>>,
    /// Rows per query page, when the query pages: the cursor is the index
    /// of the page's first row.
    pub(crate) page_size: Option<usize>,
    /// How long each query page takes.
    pub(crate) page_delay: Arc<Mutex<Duration>>,
    /// The cursor of each query.
    pub(crate) queried: Arc<Mutex<Vec<Option<String>>>>,
    pub(crate) users: Arc<Mutex<Vec<NotionUser>>>,
    /// Whether the user directory refuses the connection.
    pub(crate) users_forbidden: Arc<Mutex<bool>>,
    /// Whether every request is rate limited.
    pub(crate) rate_limited: Arc<Mutex<bool>>,
    /// Rows whose relation "Projects" (property id "pj") Notion cut off at
    /// its inline limit, with the pages it references, listed one per
    /// request.
    pub(crate) cut_relations: Arc<Mutex<HashMap<NotionId, Vec<NotionId>>>>,
    /// How long each reference listing takes.
    pub(crate) reference_delay: Arc<Mutex<Duration>>,
    /// Rows whose references Notion answers 404 for.
    pub(crate) gone_rows: Arc<Mutex<HashSet<NotionId>>>,
    /// Rows whose references fail with a transient error.
    pub(crate) failing_rows: Arc<Mutex<HashSet<NotionId>>>,
    /// Rows whose references Notion rate limits.
    pub(crate) limited_rows: Arc<Mutex<HashSet<NotionId>>>,
    /// Whether the row query answers with a list the client cannot read.
    pub(crate) malformed: Arc<Mutex<bool>>,
    /// Query cursors Notion fails with a transient error.
    pub(crate) failing_cursors: Arc<Mutex<HashSet<String>>>,
    /// How many user directory pages were read.
    pub(crate) directory_reads: Arc<Mutex<usize>>,
    /// How many reference pages were read.
    pub(crate) reference_reads: Arc<Mutex<usize>>,
}

impl NotionApi for FakeNotion {
    async fn search(
        &self,
        object: SearchObject,
        _cursor: Option<String>,
    ) -> Result<Paged<SearchHit>, NotionError> {
        assert_eq!(object, SearchObject::DataSource);
        if *self.rate_limited.lock().unwrap() {
            return Err(NotionError::RateLimited {
                retry_after: Some(Duration::from_secs(20)),
            });
        }
        Ok(Paged {
            results: self
                .source
                .lock()
                .unwrap()
                .iter()
                .cloned()
                .map(SearchHit::DataSource)
                .collect(),
            next_cursor: None,
        })
    }

    async fn page(&self, _id: &NotionId) -> Result<NotionPage, NotionError> {
        unimplemented!("syncs read rows through the data source query")
    }

    async fn page_markdown(&self, _id: &NotionId) -> Result<PageMarkdown, NotionError> {
        unimplemented!("syncs read no page bodies")
    }

    async fn data_source(&self, id: &NotionId) -> Result<NotionDataSource, NotionError> {
        self.source
            .lock()
            .unwrap()
            .clone()
            .filter(|source| &source.id == id)
            .ok_or(NotionError::NotFound)
    }

    async fn database_sources(&self, _database: &NotionId) -> Result<Vec<NotionId>, NotionError> {
        unimplemented!("syncs name data sources directly")
    }

    async fn list_views(
        &self,
        _scope: &ViewScope,
        _cursor: Option<String>,
    ) -> Result<Paged<NotionId>, NotionError> {
        unimplemented!("syncs read no saved views")
    }

    async fn retrieve_view(&self, _id: &NotionId) -> Result<NotionView, NotionError> {
        unimplemented!("syncs read no saved views")
    }

    async fn query_data_source(
        &self,
        _id: &NotionId,
        cursor: Option<String>,
    ) -> Result<RowsPage, NotionError> {
        self.queried.lock().unwrap().push(cursor.clone());
        let delay = *self.page_delay.lock().unwrap();
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let rows = self.rows.lock().unwrap().clone();
        let (page, more) = match self.page_size {
            None => (rows, None),
            Some(size) => {
                let start: usize = cursor.map(|cursor| cursor.parse().unwrap()).unwrap_or(0);
                let end = (start + size).min(rows.len());
                let more = (end < rows.len()).then(|| end.to_string());
                (rows[start..end].to_vec(), more)
            }
        };
        Ok(RowsPage {
            unread: *self.unread.lock().unwrap(),
            cut: Vec::new(),
            rows: page,
            next: match more {
                Some(cursor) => RowsNext::More { cursor },
                None if *self.truncated.lock().unwrap() => RowsNext::Truncated,
                None => RowsNext::End,
            },
        })
    }

    async fn query_rows(
        &self,
        id: &NotionId,
        cursor: Option<String>,
    ) -> Result<RowsPage, NotionError> {
        if *self.malformed.lock().unwrap() {
            return Err(NotionError::Decode(
                "query_data_source: a list of another type".to_string(),
            ));
        }
        if let Some(cursor) = &cursor
            && self.failing_cursors.lock().unwrap().contains(cursor)
        {
            return Err(NotionError::Upstream {
                status: 503,
                body: String::new(),
            });
        }
        let mut page = self.query_data_source(id, cursor).await?;
        let cut = self.cut_relations.lock().unwrap();
        page.cut = page
            .rows
            .iter()
            .filter(|row| cut.contains_key(&row.id))
            .map(|row| CutReferences {
                page: row.id.clone(),
                property_id: "pj".to_string(),
                property: "Projects".to_string(),
                kind: ReferenceKind::Relation,
            })
            .collect();
        Ok(page)
    }

    async fn page_references(
        &self,
        page: &NotionId,
        property_id: &str,
        kind: ReferenceKind,
        cursor: Option<String>,
    ) -> Result<Paged<NotionId>, NotionError> {
        assert_eq!((property_id, kind), ("pj", ReferenceKind::Relation));
        *self.reference_reads.lock().unwrap() += 1;
        let delay = *self.reference_delay.lock().unwrap();
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        if self.gone_rows.lock().unwrap().contains(page) {
            return Err(NotionError::NotFound);
        }
        if self.limited_rows.lock().unwrap().contains(page) {
            return Err(NotionError::RateLimited {
                retry_after: Some(Duration::from_secs(20)),
            });
        }
        if self.failing_rows.lock().unwrap().contains(page) {
            return Err(NotionError::Upstream {
                status: 503,
                body: String::new(),
            });
        }
        let references = self
            .cut_relations
            .lock()
            .unwrap()
            .get(page)
            .cloned()
            .unwrap_or_default();
        let at: usize = cursor.map_or(0, |cursor| cursor.parse().unwrap());
        Ok(Paged {
            results: references.get(at).cloned().into_iter().collect(),
            next_cursor: (at + 1 < references.len()).then(|| (at + 1).to_string()),
        })
    }

    async fn users(&self, _cursor: Option<String>) -> Result<Paged<NotionUser>, NotionError> {
        *self.directory_reads.lock().unwrap() += 1;
        if *self.users_forbidden.lock().unwrap() {
            return Err(NotionError::Forbidden);
        }
        Ok(Paged {
            results: self.users.lock().unwrap().clone(),
            next_cursor: None,
        })
    }
}

impl NotionConnections for FakeNotion {
    type Api = FakeNotion;

    async fn for_user(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Option<Self::Api>, NotionError> {
        Ok(self.connected.then(|| self.clone()))
    }
}

/// A user's team.
#[derive(Debug, Clone, Default)]
pub(crate) struct FakeTeam {
    pub(crate) members: Vec<MacroUserIdStr<'static>>,
}

impl TeamDirectory for FakeTeam {
    async fn team_members(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
        Ok(self.members.clone())
    }
}
