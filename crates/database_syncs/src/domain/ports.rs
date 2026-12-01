//! What the syncs service needs, and what it offers.

use std::collections::HashSet;

use call::domain::imports::ImportedCallRecord;
use databases::domain::models::{DatabaseError, Viewer};
use entity_access::domain::models::{EditAccessLevel, EntityAccessReceipt};
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{DatabaseId, DatabaseOp, OpResult, RowId, TableId};

use crate::domain::columns::TableColumn;
use crate::domain::models::{
    AvailableSources, ClaimedSync, DatabaseSync, DatabaseSyncError, FinishedRun, NewSync,
    NewSyncRecord, SourceKind, SyncId, SyncSource, SyncStatus,
};
use crate::domain::plan::{Fingerprint, RowMapping};

/// The syncs domain service.
pub trait DatabaseSyncsService: Send + Sync + 'static {
    /// Add a synced table to the receipt's database. Retrying with the same
    /// id answers the sync the first attempt made.
    fn create_sync(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        sync: NewSync,
    ) -> impl Future<Output = Result<DatabaseSync, DatabaseSyncError>> + Send;

    /// The receipt's database's syncs, oldest first.
    fn list_syncs(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
    ) -> impl Future<Output = Result<Vec<DatabaseSync>, DatabaseSyncError>> + Send;

    /// Run one of the receipt's database's syncs as soon as a worker is free.
    fn sync_now(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        sync_id: SyncId,
    ) -> impl Future<Output = Result<(), DatabaseSyncError>> + Send;

    /// Stop one of the receipt's database's syncs. Its table and rows stay.
    fn delete_sync(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        sync_id: SyncId,
    ) -> impl Future<Output = Result<(), DatabaseSyncError>> + Send;

    /// What the user can sync a table from.
    fn sources(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<AvailableSources, DatabaseSyncError>> + Send;

    /// The user's source of this kind changed: their syncs of it run soon.
    fn source_changed(
        &self,
        user: &MacroUserIdStr<'static>,
        kind: SourceKind,
    ) -> impl Future<Output = Result<(), DatabaseSyncError>> + Send;

    /// Run one due sync; whether there was one.
    fn run_due(&self) -> impl Future<Output = Result<bool, DatabaseSyncError>> + Send;
}

/// A database's slot for one source, held from the lookup until a new sync
/// is stored; dropping it releases the slot and stores nothing.
pub trait SourceClaim: Send {
    /// The database's live sync of the source, seen under the claim.
    fn live_sync(
        &mut self,
    ) -> impl Future<Output = Result<Option<DatabaseSync>, rootcause::Report>> + Send;

    /// Whether a sync under `sync_id` was deleted. The id stays locked until
    /// the claim ends, so a delete of it cannot slip in before the store.
    fn id_deleted(
        &mut self,
        sync_id: SyncId,
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Store the new sync as [`DatabaseSyncsRepo::insert_sync`] does, and
    /// release the slot.
    fn insert_sync(
        self,
        sync: NewSyncRecord,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// Where syncs and the rows they wrote are kept.
pub trait DatabaseSyncsRepo: Send + Sync + 'static {
    /// Store a new sync, due at once. A sync already stored under its id, or
    /// one deleted under it, is left as it is, and this one is not stored.
    fn insert_sync(
        &self,
        sync: NewSyncRecord,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;

    /// The sync with this id, of any database.
    fn sync(
        &self,
        sync_id: SyncId,
    ) -> impl Future<Output = Result<Option<DatabaseSync>, rootcause::Report>> + Send;

    /// The database's live sync of `source` for `creator`, if it has one: a
    /// database keeps at most one per source, and a Granola source is its
    /// creator's own meetings.
    fn source_sync(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<DatabaseSync>, rootcause::Report>> + Send;

    /// Hold the database's slot for `source` (for `creator`, when it is
    /// Granola) until the claim stores a sync or is dropped, so parallel
    /// creates of one source run one at a time.
    fn claim_source(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Self::SourceClaim, rootcause::Report>> + Send;

    /// A held slot for one source of one database.
    type SourceClaim: SourceClaim;

    /// A database's syncs, oldest first.
    fn database_syncs(
        &self,
        database_id: DatabaseId,
    ) -> impl Future<Output = Result<Vec<DatabaseSync>, rootcause::Report>> + Send;

    /// Delete a sync of the database, with its row records, and keep its id
    /// from being stored again; whether there was one.
    fn delete_sync(
        &self,
        database_id: DatabaseId,
        sync_id: SyncId,
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Make a sync of the database due now; whether there was one.
    fn mark_due(
        &self,
        database_id: DatabaseId,
        sync_id: SyncId,
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Make every sync the user created from this kind of source due now.
    fn mark_source_due(
        &self,
        created_by: &MacroUserIdStr<'static>,
        kind: SourceKind,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;

    /// Lease the most overdue sync, or one whose lease ran out, for
    /// `lease_for`. A sync marked due while leased runs again after.
    fn claim_due(
        &self,
        lease_for: std::time::Duration,
    ) -> impl Future<Output = Result<Option<ClaimedSync>, rootcause::Report>> + Send;

    /// The source rows the sync wrote.
    fn row_mappings(
        &self,
        sync_id: SyncId,
    ) -> impl Future<Output = Result<Vec<RowMapping>, rootcause::Report>> + Send;

    /// Reserve row ids for inserts about to be sent, so a run cut short
    /// retries them under the same ids. Like every row write here, it
    /// changes nothing and answers `false` unless the run holds `lease`.
    fn reserve_rows(
        &self,
        sync_id: SyncId,
        lease: uuid::Uuid,
        rows: &[(String, RowId)],
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Settle rows the table holds as the source has them: no longer
    /// refused or deferred, and their recorded source revision moved forward
    /// to the one read, never back.
    fn settle_rows(
        &self,
        sync_id: SyncId,
        lease: uuid::Uuid,
        rows: &[(String, Option<chrono::DateTime<chrono::Utc>>)],
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Mark rows whose writes a run left untried, after their batch's
    /// refusal budget ran out, so the sync counts them until they are
    /// written.
    fn defer_rows(
        &self,
        sync_id: SyncId,
        lease: uuid::Uuid,
        external_ids: &[String],
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Stamp source rows as read by scan `generation`.
    fn mark_seen(
        &self,
        sync_id: SyncId,
        lease: uuid::Uuid,
        generation: i64,
        external_ids: &[String],
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Mark source rows as refused by the table now, so later runs retry
    /// them after the others, least recently refused first. Recording a row
    /// clears the mark.
    fn park_rows(
        &self,
        sync_id: SyncId,
        lease: uuid::Uuid,
        external_ids: &[String],
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Forget source rows.
    fn forget_rows(
        &self,
        sync_id: SyncId,
        lease: uuid::Uuid,
        external_ids: &[String],
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// End a run that holds `lease`: the sync's status as stored, counted
    /// from its ledger; `None` when the run no longer held the lease.
    fn finish(
        &self,
        sync_id: SyncId,
        lease: uuid::Uuid,
        run: FinishedRun,
    ) -> impl Future<Output = Result<Option<SyncStatus>, rootcause::Report>> + Send;
}

/// A row as written: its source id, table row, cells' fingerprint, and the
/// source's revision of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenRow {
    /// The source's id for the row.
    pub external_id: String,
    /// The table row.
    pub row_id: RowId,
    /// The written cells' fingerprint.
    pub fingerprint: Fingerprint,
    /// The source's revision of the row, when it has one.
    pub revision: Option<chrono::DateTime<chrono::Utc>>,
}

/// A database and its tables, as the syncs service reads them.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncDatabase {
    /// Its tables, in tab order.
    pub tables: Vec<SyncTable>,
}

/// A table and its columns.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncTable {
    /// The table.
    pub id: TableId,
    /// Its name.
    pub name: String,
    /// Its columns, in display order.
    pub columns: Vec<TableColumn>,
}

/// Synced tables through the databases service, so every write keeps its
/// validation, journal and events.
pub trait SyncTables: Send + Sync + 'static {
    /// The database's tables; `None` when it is gone or trashed.
    fn database(
        &self,
        database_id: DatabaseId,
    ) -> impl Future<Output = Result<Option<SyncDatabase>, DatabaseError>> + Send;

    /// Which of `rows` the table still has.
    fn existing_rows(
        &self,
        database_id: DatabaseId,
        table_id: TableId,
        rows: &[RowId],
    ) -> impl Future<Output = Result<HashSet<RowId>, DatabaseError>> + Send;

    /// Apply ops as `viewer`, all or none: a new synced table's.
    fn apply(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: Viewer,
        ops: Vec<DatabaseOp>,
    ) -> impl Future<Output = Result<Vec<OpResult>, DatabaseError>> + Send;

    /// Apply a run's ops as `viewer`, all or none, only while the run holds
    /// the sync's lease, recording `written` in the sync's ledger in the same
    /// transaction: [`DatabaseError::SyncLeaseLost`] when it no longer does.
    fn apply_fenced(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: Viewer,
        ops: Vec<DatabaseOp>,
        fence: SyncFence<'_>,
    ) -> impl Future<Output = Result<Vec<OpResult>, DatabaseError>> + Send;
}

/// A run's write: under which sync and lease, and the rows it leaves the
/// ledger with.
#[derive(Debug, Clone, Copy)]
pub struct SyncFence<'rows> {
    /// The sync.
    pub sync_id: SyncId,
    /// The lease the run holds.
    pub lease: uuid::Uuid,
    /// The rows the write leaves recorded.
    pub written: &'rows [WrittenRow],
}

/// The user's Granola meetings imported into Macro.
pub trait GranolaMeetings: Send + Sync + 'static {
    /// Whether the user's Granola connection syncs meetings into Macro.
    fn connected(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;

    /// Every meeting the user imported from Granola.
    fn meetings(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<ImportedCallRecord>, rootcause::Report>> + Send;
}

/// The people a user's synced tables may name: their team.
pub trait TeamDirectory: Send + Sync + 'static {
    /// The user and the other members of their team.
    fn team_members(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>> + Send;
}
