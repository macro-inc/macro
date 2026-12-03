//! A synced table, where it reads from, and how its last run went.

use chrono::{DateTime, Utc};
use databases::domain::models::DatabaseError;
use import_notion::domain::model::NotionId;
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{ColumnId, DatabaseId, TableId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A sync's id.
pub type SyncId = Uuid;

/// What a synced table mirrors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncSource)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SyncSource {
    /// The creator's meetings imported from Granola.
    GranolaMeetings,
    /// One Notion data source (a Notion database's table), read through the
    /// creator's Notion connection.
    #[serde(rename_all = "camelCase")]
    NotionDataSource {
        /// The data source.
        #[schema(value_type = String)]
        data_source_id: NotionId,
    },
}

impl SyncSource {
    /// Which kind of source it is.
    pub fn kind(&self) -> SourceKind {
        match self {
            SyncSource::GranolaMeetings => SourceKind::GranolaMeetings,
            SyncSource::NotionDataSource { .. } => SourceKind::NotionDataSource,
        }
    }
}

/// A kind of source, as stored.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::AsRefStr, strum::EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum SourceKind {
    /// Granola meetings.
    GranolaMeetings,
    /// A Notion data source.
    NotionDataSource,
}

/// One field of a Granola meeting a synced table keeps.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
    strum::AsRefStr,
)]
#[schema(as = DatabaseSyncGranolaField)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum GranolaField {
    /// The meeting's title.
    Title,
    /// When it started.
    Date,
    /// Who attended, by name.
    Attendees,
    /// Granola's summary.
    Summary,
    /// The meeting in Granola.
    Link,
    /// The meeting's call in Macro.
    Call,
}

/// A source field a column of a synced table holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncField)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum SyncField {
    /// A field of a Granola meeting.
    Granola {
        /// Which one.
        field: GranolaField,
    },
    /// A property of a Notion data source.
    #[serde(rename_all = "camelCase")]
    Notion {
        /// The property's id, which survives renames.
        property_id: String,
    },
}

/// A column the sync writes, and the field it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncColumn)]
#[serde(rename_all = "camelCase")]
pub struct SyncedColumn {
    /// The source field.
    pub field: SyncField,
    /// The column.
    #[schema(value_type = Uuid)]
    pub column: ColumnId,
}

/// Why a column stopped syncing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncDetachReason)]
#[serde(rename_all = "snake_case")]
pub enum DetachReason {
    /// Someone deleted the column.
    Deleted,
    /// The column's type changed, in Macro or in the source, so the field's
    /// values no longer fit it.
    TypeChanged,
}

/// A column that no longer syncs. Its cells stay as they are, and the sync
/// never adds its field back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncDetachedColumn)]
#[serde(rename_all = "camelCase")]
pub struct DetachedColumn {
    /// The source field it held.
    pub field: SyncField,
    /// The column.
    #[schema(value_type = Uuid)]
    pub column: ColumnId,
    /// Why it stopped.
    pub reason: DetachReason,
}

/// Why a sync's last run failed.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
    strum::AsRefStr,
    strum::EnumString,
)]
#[schema(as = DatabaseSyncFailure)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum SyncFailure {
    /// The creator's connection to the source is gone or turned off.
    SourceDisconnected,
    /// The source no longer exists, or the connection may not read it.
    SourceNotFound,
    /// The source could not be read just now.
    SourceUnavailable,
    /// The sync's creator can no longer edit the database.
    CreatorLostAccess,
    /// The database is trashed or its table is gone.
    DatabaseUnavailable,
    /// Macro failed to write the table.
    Internal,
}

/// How a sync stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncStatus)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SyncStatus {
    /// It has not run yet.
    Pending,
    /// Its last run wrote every row.
    Synced,
    /// Its last run finished without everything: the table refused some
    /// rows, such as a value a column does not allow, or the run stopped
    /// reading the source early. Every run tries refused rows again, after
    /// the rest, and resumes a read where the last one stopped.
    #[serde(rename_all = "camelCase")]
    Partial {
        /// The source rows the table does not hold as the source has them.
        skipped_rows: u32,
        /// Whether the run read the whole source. When it did not, rows
        /// past where it stopped wait for later runs, and no row was
        /// deleted.
        read_complete: bool,
    },
    /// Its last run failed; it tries again on its schedule.
    Failed {
        /// Why.
        failure: SyncFailure,
    },
}

/// A table of a database kept in sync with a source.
#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSync {
    /// Identifier.
    #[schema(value_type = Uuid)]
    pub id: SyncId,
    /// The database.
    #[schema(value_type = Uuid)]
    pub database_id: DatabaseId,
    /// The table the sync writes.
    #[schema(value_type = Uuid)]
    pub table_id: TableId,
    /// Who created it; its writes act with their access and read the source
    /// through their connection.
    #[schema(value_type = String)]
    pub created_by: MacroUserIdStr<'static>,
    /// What it mirrors.
    pub source: SyncSource,
    /// The columns it writes.
    pub columns: Vec<SyncedColumn>,
    /// The columns it stopped writing.
    pub detached_columns: Vec<DetachedColumn>,
    /// How its last run went.
    pub status: SyncStatus,
    /// When a run last succeeded.
    #[schema(required = true)]
    pub last_synced_at: Option<DateTime<Utc>>,
    /// Creation time.
    pub created_at: DateTime<Utc>,
}

/// A sync to create, under an id its client minted so a retry finds it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, utoipa::ToSchema)]
#[schema(as = CreateDatabaseSyncRequest)]
#[serde(rename_all = "camelCase")]
pub struct NewSync {
    /// Its id, minted by the client (UUIDv7).
    #[schema(value_type = Uuid)]
    pub id: SyncId,
    /// What it mirrors.
    pub source: SyncSource,
}

/// A sync as it is first stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSyncRecord {
    /// Identifier.
    pub id: SyncId,
    /// The database.
    pub database_id: DatabaseId,
    /// The table.
    pub table_id: TableId,
    /// Who created it.
    pub created_by: MacroUserIdStr<'static>,
    /// What it mirrors.
    pub source: SyncSource,
    /// The columns it starts with.
    pub columns: Vec<SyncedColumn>,
}

/// Where a database's slot for one source stands once a create claims it.
#[derive(Debug, Clone, PartialEq)]
pub enum SourceClaim {
    /// The source already has a live sync.
    Live(DatabaseSync),
    /// A create of the source holds the slot under this sync id, perhaps
    /// this one: whoever comes next finishes it, under its id and table.
    Pending(SyncId),
    /// No create holds the slot, and the create's id names a live sync, a
    /// deleted one, or another slot's claim.
    IdTaken,
    /// Another create held the slot longer than a claim waits for it.
    Busy,
    /// The database, or the creator's profile, was deleted.
    Gone,
    /// The claim was chosen to break a deadlock; a retry may succeed.
    Interrupted,
}

/// How a claim's finish ended.
#[derive(Debug, Clone, PartialEq)]
pub enum FinishedClaim {
    /// This finish stored the claim's sync.
    Stored(DatabaseSync),
    /// The slot already has a live sync: the claim's own, stored by another
    /// create, or one a writer that ignores claims stored. The claim, if it
    /// stood, is dropped.
    Live(DatabaseSync),
    /// The claim was stopped, or finished and its sync since removed:
    /// nothing was stored.
    Ended,
    /// Another create held the slot longer than a finish waits for it.
    Busy,
    /// The finish was chosen to break a deadlock; a retry may succeed.
    Interrupted,
}

/// A Notion data source the creator's connection can read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncNotionDataSource)]
#[serde(rename_all = "camelCase")]
pub struct NotionDataSourceSummary {
    /// The data source.
    #[schema(value_type = String)]
    pub id: NotionId,
    /// Its title.
    pub title: String,
}

/// Whether the user has connected Granola.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncGranolaSource)]
#[serde(rename_all = "camelCase")]
pub struct GranolaAvailability {
    /// Whether a Granola connection syncs meetings into Macro.
    pub connected: bool,
}

/// Whether the user has connected Notion, and what it can read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncNotionSource)]
#[serde(rename_all = "camelCase")]
pub struct NotionAvailability {
    /// Whether Notion is connected.
    pub connected: bool,
    /// The data sources the connection can read, most recently edited
    /// first; empty when not connected.
    pub data_sources: Vec<NotionDataSourceSummary>,
}

/// What a user can sync a table from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = DatabaseSyncSources)]
#[serde(rename_all = "camelCase")]
pub struct AvailableSources {
    /// Granola meetings.
    pub granola: GranolaAvailability,
    /// Notion data sources.
    pub notion: NotionAvailability,
}

/// A sync a worker holds until its lease runs out.
#[derive(Debug, Clone, PartialEq)]
pub struct ClaimedSync {
    /// The sync.
    pub sync: DatabaseSync,
    /// The lease; finishing the run takes it.
    pub lease: Uuid,
    /// Where the sync's scan of its source stands.
    pub scan: SyncScan,
    /// The W3C traceparent of the request that last made the sync due.
    pub traceparent: Option<String>,
}

/// What a run leaves behind.
#[derive(Debug, Clone, PartialEq)]
pub struct FinishedRun {
    /// The columns it writes now.
    pub columns: Vec<SyncedColumn>,
    /// The columns it stopped writing.
    pub detached_columns: Vec<DetachedColumn>,
    /// `None` when the run succeeded.
    pub failure: Option<SyncFailure>,
    /// Whether a successful run read the whole source.
    pub read_complete: bool,
    /// Where the sync's scan of its source stands after the run.
    pub scan: SyncScan,
    /// When it runs next, unless something marks it due sooner.
    pub next_run_in: std::time::Duration,
}

/// A sync's scan of its source, which may span runs: each run reads a part
/// and stamps the rows it read with the scan's generation, so the run that
/// ends a clean scan deletes exactly the rows no part of it read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncScan {
    /// The scan in progress, or the last one finished.
    pub generation: i64,
    /// Whether every part so far read every row it was given.
    pub clean: bool,
    /// Where the next part starts; `None` once the scan ended, so the next
    /// run starts a new one.
    pub cursor: Option<String>,
}

/// Why a sync use case failed.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseSyncError {
    /// No such sync or database, or none the caller can see.
    #[error("not found")]
    NotFound,
    /// The caller may not do this.
    #[error("{0}")]
    Forbidden(&'static str),
    /// The id names another sync.
    #[error("the id names another sync")]
    IdTaken,
    /// Another create of the same source is storing its claim; retry
    /// shortly.
    #[error("another create of this source is in progress")]
    SlotBusy,
    /// Another change to the database or its users interrupted the create;
    /// a retry may succeed.
    #[error("the database changed while the synced table was made")]
    CreateInterrupted,
    /// The create's claim was stopped, or finished and its sync removed,
    /// before this create made its table: nothing was made.
    #[error("the sync this create was making was stopped or removed meanwhile")]
    ClaimEnded,
    /// The user has not connected the source.
    #[error("connect the source first")]
    SourceDisconnected,
    /// The source does not exist, or the connection may not read it.
    #[error("the source was not found, or the connection may not read it")]
    SourceNotFound,
    /// The source could not be read.
    #[error("the source could not be read: {0}")]
    SourceUnavailable(rootcause::Report),
    /// The source asked Macro to slow down, and retries ran out.
    #[error("the source is rate limited; retry after {retry_after:?}")]
    RateLimited {
        /// How long the source asked to wait, when it said.
        retry_after: Option<std::time::Duration>,
    },
    /// The databases service refused or failed. Shown and logged by class
    /// only: a refusal can quote the synced source's values or titles.
    #[error("the databases service refused or failed ({})", database_error_class(.0))]
    Database(DatabaseError),
    /// Persistence failure.
    #[error("repository error: {0}")]
    Repository(rootcause::Report),
}

/// A content-free name for a databases service error.
pub fn database_error_class(error: &DatabaseError) -> &'static str {
    match error {
        DatabaseError::RowInUse => "row_in_use",
        DatabaseError::OptionInUse => "option_in_use",
        DatabaseError::NotFound => "not_found",
        DatabaseError::Unauthorized => "unauthorized",
        DatabaseError::InvalidAppearance(_) => "invalid_appearance",
        DatabaseError::InvalidSchemaOperation(_) => "invalid_schema_operation",
        DatabaseError::InvalidSharing(_) => "invalid_sharing",
        DatabaseError::VersionConflict => "version_conflict",
        DatabaseError::InvalidOp(_) => "invalid_op",
        DatabaseError::SyncLeaseLost => "sync_lease_lost",
        DatabaseError::Repo(_) => "repository",
    }
}
