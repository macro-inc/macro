//! Company/contact pipelines: CRM policy over reusable database storage.

mod activity;
mod columns;
pub mod records;
mod references;
mod sharing;
use columns::{generic_columns, tracked_columns};
use sharing::{requested_channel_grants, share_permission};
pub mod requirements;
use records::PipelineRecord;
use references::primary_references;

#[cfg(test)]
mod test;

use requirements::StageRequirement;

use super::{
    auth::CrmTeamReceipt,
    import_requests::{ImportMark, ImportReceipt, ImportRecordKind, ImportRequest},
    stages::{DefaultStageStore, DefaultStages},
};
use bot_id::BotId;
use chrono::{DateTime, Utc};
use databases_core::{
    models::{
        AppliedOps, CardPosition, ColumnDetail, ColumnId, DatabaseError, DatabaseId, OpBatch,
        RowId, TableDetail, TableId, TableVersion, ViewId, Viewer,
    },
    provisioning::{ProvisionedColumn, StorageBlueprint},
    storage::{
        DatabaseStorageService, DatabaseStorageTransactions, StorageRow, StorageRows,
        StorageRowsQuery, StorageRowsRead, StorageTableRows,
    },
};
use entity_access_core::{
    models::{
        AccessError, AccessLevel, EditAccessLevel, EntityAccessAuth, EntityAccessReceipt,
        EntityType, MemberTeamRole, OwnerAccessLevel, RequiredPermission, ViewAccessLevel,
    },
    ports::{AccessiblePipelines, EntityAccessService},
    telemetry::span_count,
};
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::{
    SharePermissionV2, UpdateSharePermissionRequestV2,
    channel_share_permission::{
        ChannelSharePermission, UpdateChannelSharePermission, UpdateOperation,
    },
};
use properties_types::EntityType as PropertyEntityType;
use properties_types::service::property_value::PropertyValue;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
use uuid::Uuid;

/// Which CRM entity each row references. Fixed when a pipeline is created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PipelineRecordType {
    /// Company memberships.
    Company,
    /// Contact memberships.
    Contact,
}

impl PipelineRecordType {
    /// Database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Company => "company",
            Self::Contact => "contact",
        }
    }
    /// The primary reference's property type.
    pub fn property_type(self) -> PropertyEntityType {
        match self {
            Self::Company => PropertyEntityType::Company,
            Self::Contact => PropertyEntityType::Contact,
        }
    }
    /// The kind of record the primary column's cells reference.
    pub fn entity_kind(self) -> databases_types::EntityKind {
        match self {
            Self::Company => databases_types::EntityKind::Company,
            Self::Contact => databases_types::EntityKind::Contact,
        }
    }
}

/// Initial sharing, or the desired team grant. Individual ownership is preserved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PipelineSharing {
    /// Only the creator, by default.
    #[default]
    Private,
    /// Creator owns; current team members may edit.
    Team,
}

/// Request to create an empty pipeline: the standard CRM columns for a tracked
/// record, or one Name column, like a new database, for a generic pipeline.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreatePipeline {
    /// Pipeline name.
    pub name: String,
    /// Company or contact entries; omitted, a generic pipeline of free-form rows.
    #[serde(default)]
    pub record_type: Option<PipelineRecordType>,
    /// Defaults to private.
    #[serde(default)]
    pub sharing: PipelineSharing,
}

/// Pipeline metadata; table schema and data are read through the database service.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Pipeline {
    /// Entity identity, used with `CrmPipeline` access receipts.
    pub id: Uuid,
    /// Team owning the pipeline; references retain their own access controls.
    pub team_id: Uuid,
    /// Owning user; sharing never changes ownership.
    pub user_id: String,
    /// Pipeline display name.
    pub name: String,
    /// Kind of the primary reference; `None` for a generic pipeline, whose
    /// primary column is plain text.
    #[schema(required = true)]
    pub record_type: Option<PipelineRecordType>,
    /// Dedicated backing database.
    #[schema(value_type = Uuid)]
    pub database_id: DatabaseId,
    /// Table of entries.
    #[schema(value_type = Uuid)]
    pub table_id: TableId,
    /// A tracked pipeline's protected record reference. A generic pipeline's
    /// Name, which names no column once someone deletes it.
    #[schema(value_type = Uuid)]
    pub primary_column_id: ColumnId,
    /// Stable identities for Outcome and amount/currency fields.
    pub commercial_fields: super::pipeline_commercial::CommercialFields,
    /// Currency code new monetary entries in this pipeline's team start with.
    #[serde(default = "super::pipeline_commercial::default_currency")]
    pub default_currency: String,
    /// Internal identity retained even after the optional activity field is deleted.
    #[serde(skip)]
    pub last_activity_column_id: Option<ColumnId>,
    /// Whether the pipeline has a team grant.
    pub sharing: PipelineSharing,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Trashed pipelines are omitted from navigation.
    #[schema(required = true)]
    pub trashed_at: Option<DateTime<Utc>>,
}

/// Metadata together with the caller's effective grant.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccessiblePipeline {
    /// Pipeline metadata.
    #[serde(flatten)]
    pub pipeline: Pipeline,
    /// Highest effective access.
    pub grant: AccessLevel,
}

/// A pipeline row and the company or contact its primary column references.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipelineReference {
    /// The pipeline holding the row.
    pub pipeline_id: Uuid,
    /// The row.
    pub row_id: RowId,
    /// The referenced company or contact.
    pub record_id: Uuid,
}

/// A row of a live pipeline whose cell, in a column of its table, references
/// an entity, before any access check: what the repository finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineRowMatch {
    /// The referenced entity's id, as the cell holds it.
    pub referenced_id: String,
    /// The pipeline holding the row.
    pub pipeline_id: Uuid,
    /// The row.
    pub row_id: RowId,
    /// The company or contact its primary column references, in a pipeline
    /// that tracks records.
    pub record_id: Option<Uuid>,
    /// Its primary column's text, in a generic pipeline.
    pub title: Option<String>,
}

/// A row of a pipeline the viewer can open whose cell references an entity
/// (a project, say): what the entity lists as Referenced by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineRowReference {
    /// The referenced entity's id, as the cell holds it.
    pub referenced_id: String,
    /// The row.
    pub row_id: RowId,
    /// The pipeline holding the row.
    pub pipeline_id: Uuid,
    /// The pipeline's name.
    pub pipeline_name: String,
    /// What the pipeline's rows are for; `None` in a generic pipeline.
    pub record_type: Option<PipelineRecordType>,
    /// The company or contact the row is for, in a pipeline that tracks one.
    pub record_id: Option<Uuid>,
    /// The row's title in a generic pipeline: its primary column's text.
    pub title: Option<String>,
}

/// How many pipeline rows an entity lists as referencing it: the first ones
/// the viewer can open.
pub const MAX_REFERENCING_PIPELINE_ROWS: usize = 200;

/// How many referencing pipeline rows are read for each entity before access
/// is checked, so rows of pipelines the viewer cannot open rarely crowd out
/// the [`MAX_REFERENCING_PIPELINE_ROWS`] it can.
pub const MAX_REFERENCING_PIPELINE_CANDIDATES: u16 = 2_000;

/// How many trashed pipelines the Trash lists, the most recently trashed.
pub const MAX_TRASHED_PIPELINES: usize = 100;

/// A row of a pipeline the viewer can see, for the company or contact it references.
#[derive(Debug, Clone)]
pub struct PipelineEntry {
    /// The row.
    pub row_id: RowId,
    /// The referenced company or contact.
    pub record_id: Uuid,
    /// The pipeline and the viewer's grant on it, shared by its entries.
    pub pipeline: Arc<AccessiblePipeline>,
    /// The pipeline's columns in display order, shared by its entries.
    pub columns: Arc<[ColumnDetail]>,
    /// Populated cells by column.
    pub cells: HashMap<ColumnId, PropertyValue>,
}

/// All records needed for atomic provisioning.
pub struct PipelineBlueprint {
    /// Pipeline identity.
    pub id: Uuid,
    /// CRM team.
    pub team_id: Uuid,
    /// Primary reference kind, if it tracks a record.
    pub record_type: Option<PipelineRecordType>,
    /// Outcome and amount/currency fields provisioned with a tracked pipeline's table.
    pub commercial_fields: super::pipeline_commercial::CommercialFields,
    /// Computed company activity field, absent for other pipeline kinds.
    pub last_activity_column_id: Option<ColumnId>,
    /// Initial grants.
    pub sharing: PipelineSharing,
    /// Schema owned by the database domain.
    pub database: StorageBlueprint,
    /// Pipeline-owned display name.
    pub name: String,
    /// Initial owner.
    pub creator: MacroUserIdStr<'static>,
    /// Protected company/contact reference, or a generic pipeline's Name.
    pub primary_column_id: ColumnId,
    /// The import request this pipeline is made for: its receipt is stamped
    /// in the transaction that makes the pipeline.
    pub import: Option<ImportMark>,
}

/// The records a row write names in its pipeline's record column, held
/// against deletion until the write commits: a record deleted while the
/// write runs would otherwise leave an entry naming a record that is gone.
#[derive(Debug, Clone, Copy)]
pub struct NamedRecords<'a> {
    /// The pipeline's record type.
    pub record_type: PipelineRecordType,
    /// The records' ids.
    pub ids: &'a [Uuid],
}

/// The write lock of an import's deal write.
#[derive(Debug)]
pub enum ImportWriteLock<Guard> {
    /// The team, the records and the pipeline, locked.
    Locked(Guard),
    /// The pipeline is gone or trashed.
    PipelineGone,
    /// A record the write names is gone.
    RecordGone,
    /// The team is gone.
    TeamGone,
    /// A lock wait ran past the timeout, or lost a deadlock.
    Contended,
}

/// A pipeline lifecycle lock, with retriable contention kept distinct from failure.
#[derive(Debug)]
pub enum PipelineLock<Guard> {
    /// The live pipeline, locked.
    Locked(Guard),
    /// The pipeline is gone or trashed.
    Gone,
    /// A record the write names is gone.
    RecordGone,
    /// A lock wait ran past the timeout, or lost a deadlock.
    Contended,
}

impl<Guard> PipelineLock<Guard> {
    fn into_guard(self) -> Result<Guard, PipelineError> {
        match self {
            Self::Locked(guard) => Ok(guard),
            Self::Gone => Err(PipelineError::NotFound),
            Self::RecordGone => Err(AccessError::Unauthorized.into()),
            Self::Contended => Err(super::model::CrmError::Contended.into()),
        }
    }
}

/// A member's membership, read under a share lock.
#[derive(Debug, Clone, Copy)]
pub enum LockedMember {
    /// Their current team and whether they may use its CRM; `None` when
    /// they are in no team.
    Current(Option<(Uuid, bool)>),
    /// A membership change held the row past the lock timeout.
    Contended,
}

/// An import request's receipt, locked for a write.
#[derive(Debug, Clone, Copy)]
pub enum LockedImportRequest {
    /// The receipt, if the request was reserved.
    Locked(Option<ImportReceipt>),
    /// Another write for the same request held it past the lock timeout.
    Contended,
}

/// What a pipeline create did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineCreated {
    /// Made and committed.
    Created,
    /// An import's create was refused and rolled back.
    Refused(ImportRefusal),
}

/// What reserving an import request found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reservation {
    /// Reserved now or before, for the kind asked.
    Reserved(ImportReceipt),
    /// Reserved before for another kind of record.
    OtherKind,
    /// The request's team is gone, with its receipts.
    TeamGone,
}

/// Why an import's pipeline create was refused in its transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportRefusal {
    /// Another write made the request's pipeline first.
    AlreadyMade,
    /// The member is no longer in the request's team.
    TeamChanged,
    /// The member no longer has CRM access in the request's team.
    AccessDenied,
    /// A member change held the member's row past the lock timeout.
    Contended,
}

/// What an import entry write did.
#[derive(Debug, Clone)]
pub enum ImportEntryWrite {
    /// Added the entry and stamped its receipt, in one transaction.
    Added(AppliedOps),
    /// Another write made the entry first; this is its receipt.
    Made(ImportReceipt),
}

/// What an import request's pipeline is now.
#[derive(Debug, Clone)]
pub enum ImportedPipeline {
    /// The pipeline, with the creator's grant on it.
    Live {
        /// The pipeline.
        pipeline: Box<AccessiblePipeline>,
        /// False when this call made it, true when an earlier call did.
        replayed: bool,
    },
    /// The pipeline the request made was deleted or trashed since: it is not
    /// made again.
    Unavailable,
}

/// Errors crossing the pipeline boundary.
#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    /// Invalid user input.
    #[error("{0}")]
    Invalid(&'static str),
    /// Missing or inaccessible pipeline.
    #[error("Pipeline not found")]
    NotFound,
    /// Access-layer refusal.
    #[error(transparent)]
    Access(#[from] AccessError),
    /// CRM policy failure.
    #[error(transparent)]
    Crm(#[from] super::model::CrmError),
    /// Database operation failure.
    #[error(transparent)]
    Database(#[from] databases_core::models::DatabaseError),
    /// Persistence failure.
    #[error("Pipeline storage failed: {0}")]
    Storage(rootcause::Report),
}

impl PipelineError {
    /// What kind of failure this is, for telemetry: unlike its message, it
    /// never quotes a pipeline's name or stages.
    pub fn import_error_kind(&self) -> &'static str {
        match self {
            PipelineError::Invalid(_) => "invalid",
            PipelineError::NotFound => "not_found",
            PipelineError::Access(_) => "access",
            PipelineError::Crm(error) => error.import_error_kind(),
            PipelineError::Database(_) => "database",
            PipelineError::Storage(_) => "storage",
        }
    }
}

/// Persistence contract. Transactions and grant writes belong to the adapter.
pub trait PipelineRepo: Send + Sync + 'static + super::auth::CrmMemberAccess {
    /// Adapter error.
    type Error: std::error::Error + Send + Sync + 'static;
    /// Holds a live pipeline against concurrent trash/deletion.
    type Guard: Send;
    /// Acquire a lifecycle guard for reads and writes.
    fn lock_live(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<Self::Guard>, Self::Error>> + Send;
    /// [`Self::lock_live`] for an import's resume, which reports a lock wait
    /// past the timeout, or a lost deadlock, as contended.
    fn lock_live_for_import(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<PipelineLock<Self::Guard>, Self::Error>> + Send;
    /// Acquire one lifecycle guard for reads over several pipelines: those of
    /// `ids` still live, read under it. While held, none of them is trashed,
    /// deleted, renamed or written through its write guard.
    fn lock_live_many(
        &self,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<(Self::Guard, Vec<Pipeline>), Self::Error>> + Send;
    /// [`Self::lock_write`] for an import's deal write into `team`: the team
    /// row is locked first (key share), as company and contact creates do, so
    /// a team deletion either waits for the write or finishes before it, never
    /// a lock cycle through the members and receipts it cascades into.
    fn lock_import_write(
        &self,
        id: Uuid,
        team: Uuid,
        records: Option<NamedRecords<'_>>,
    ) -> impl Future<Output = Result<ImportWriteLock<Self::Guard>, Self::Error>> + Send;
    /// The table's version now, or `None` once the table is gone.
    fn table_version(
        &self,
        table: TableId,
    ) -> impl Future<Output = Result<Option<TableVersion>, Self::Error>> + Send;
    /// The versions now of those of `tables` not gone.
    fn table_versions(
        &self,
        tables: &[TableId],
    ) -> impl Future<Output = Result<HashMap<TableId, TableVersion>, Self::Error>> + Send;
    /// Serialize policy changes and row writes for one live pipeline. The
    /// `records` a row write names are locked first (key share, in id order,
    /// as a merge locks records before their pipelines), so a deletion of one
    /// waits for the write and then finds the entry, or finishes first and the
    /// write is refused.
    fn lock_write(
        &self,
        id: Uuid,
        records: Option<NamedRecords<'_>>,
    ) -> impl Future<Output = Result<PipelineLock<Self::Guard>, Self::Error>> + Send;
    /// Record a newly provisioned activity column under the pipeline write guard.
    fn set_activity_column(
        &self,
        guard: &mut Self::Guard,
        id: Uuid,
        column: ColumnId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    /// Last email interaction for readable companies only. Denied records are absent.
    fn company_activity(
        &self,
        viewer: &str,
        records: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, DateTime<Utc>>, Self::Error>> + Send;
    /// Read stage rules, keyed by stable column and option identities.
    fn stage_requirements(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Vec<StageRequirement>, Self::Error>> + Send;
    /// Replace the required fields for one stage; an empty list removes its rule.
    fn set_stage_requirement(
        &self,
        id: Uuid,
        rule: &StageRequirement,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    /// Rename pipeline metadata.
    fn rename(&self, id: Uuid, name: &str) -> impl Future<Output = Result<(), Self::Error>> + Send;
    /// Update pipeline lifecycle metadata.
    fn set_trashed(
        &self,
        id: Uuid,
        trashed: bool,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    /// Facts used by creation policy.
    fn crm_enabled(&self, team: Uuid) -> impl Future<Output = Result<bool, Self::Error>> + Send;
    /// Read pipeline metadata for a known set of accessible identities.
    fn get_many(
        &self,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<Pipeline>, Self::Error>> + Send;
    /// Rows of live pipelines tracking `record_type`, in any team, whose
    /// primary column references one of `records`, grouped by pipeline in
    /// each one's row order; `pipeline` narrows them to one pipeline. Reads
    /// only the cells that reference `records`.
    fn referencing_rows(
        &self,
        record_type: PipelineRecordType,
        records: &[Uuid],
        pipeline: Option<Uuid>,
    ) -> impl Future<Output = Result<Vec<PipelineReference>, Self::Error>> + Send;
    /// Rows of live pipelines, in any team, whose cells in a column of their
    /// table reference one of `entity_ids` of `kind`, at most `limit` for
    /// each id, by pipeline name, then row position. Reads only the cells
    /// that reference them; access is the caller's to check.
    fn rows_referencing(
        &self,
        kind: databases_types::EntityKind,
        entity_ids: &[String],
        limit: u16,
    ) -> impl Future<Output = Result<Vec<PipelineRowMatch>, Self::Error>> + Send;
    /// The companies or contacts among `records` that `viewer` would see
    /// as a current member of the record's team. Team records do not require
    /// CRM access; private records and private parents require their owner
    /// with effective CRM access. Team roles do not bypass private ownership:
    /// a member sees no hidden company, hidden contact or contact under a
    /// hidden company, and private records remain owner-only. Each is named
    /// as `POST /crm/previews` names it.
    fn record_names(
        &self,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> impl Future<Output = Result<Vec<PipelineRecord>, Self::Error>> + Send;
    /// Ascending 1-based display-name ranks for readable named records among
    /// `records`, using [`Self::record_names`]'s visibility and the ICU
    /// case-insensitive collation of the CRM lists. Unreadable, missing and
    /// unnamed records are omitted so they sort last in both directions without
    /// exposing their names or relative order.
    fn record_sort_ranks(
        &self,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, u64>, Self::Error>> + Send;
    /// [`Self::record_names`] paired with [`Self::record_sort_ranks`] from one
    /// consistent read snapshot so callers sorting returned payloads never
    /// rank a concurrent rename against stale names.
    fn ranked_record_names(
        &self,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> impl Future<Output = Result<records::RankedPipelineRecords, Self::Error>> + Send {
        async move {
            let named = self.record_names(record_type, viewer, records).await?;
            let ids: Vec<Uuid> = named
                .iter()
                .filter(|record| record.name.is_some())
                .map(|record| record.id)
                .collect();
            let ranks = if ids.len() <= 1 {
                HashMap::new()
            } else {
                self.record_sort_ranks(record_type, viewer, &ids).await?
            };
            Ok(records::RankedPipelineRecords {
                records: named,
                ranks,
            })
        }
    }
    /// The user's current team and whether they may use its CRM, in one
    /// read; `None` when they are in no team.
    fn current_member_access(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Option<(Uuid, bool)>, super::model::CrmError>> + Send;
    /// Insert metadata, backing database and grants atomically. An import's
    /// create checks its member and stamps its receipt in that transaction,
    /// and is refused (nothing written) when either fails.
    fn create(
        &self,
        blueprint: &PipelineBlueprint,
    ) -> impl Future<Output = Result<PipelineCreated, Self::Error>> + Send;
    /// Reserve an import `request` for a record of `kind` (a pipeline or a
    /// pipeline entry), or read the receipt it was reserved with before.
    fn reserve_import_request(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> impl Future<Output = Result<Reservation, Self::Error>> + Send;
    /// The receipt `request` was reserved with, if it was, of whatever kind.
    fn read_import_request(
        &self,
        request: &ImportRequest,
    ) -> impl Future<Output = Result<Option<ImportReceipt>, Self::Error>> + Send;
    /// The receipt `request` was reserved with, locked in `guard`'s
    /// transaction until it ends.
    fn lock_import_request_in(
        &self,
        guard: &mut Self::Guard,
        request: &ImportRequest,
    ) -> impl Future<Output = Result<LockedImportRequest, Self::Error>> + Send;
    /// `user`'s current team and whether they may use its CRM, read with a
    /// share lock in `guard`'s transaction until it ends, so a membership
    /// removal or CRM-access change waits for the write.
    fn lock_member_in(
        &self,
        guard: &mut Self::Guard,
        user: &str,
    ) -> impl Future<Output = Result<LockedMember, Self::Error>> + Send;
    /// Stamp `mark`'s receipt in `guard`'s transaction; `false` when another
    /// write made its record first.
    fn mark_import_in(
        &self,
        guard: &mut Self::Guard,
        mark: &ImportMark,
    ) -> impl Future<Output = Result<bool, Self::Error>> + Send;
    /// Commit what was written in `guard`'s transaction, releasing its locks.
    fn commit_write(
        &self,
        guard: Self::Guard,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    /// Change the owning team's grant; ownership remains unchanged.
    fn share(
        &self,
        pipeline: &Pipeline,
        sharing: PipelineSharing,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
    /// The channels, direct messages included, the pipeline is shared with.
    fn channel_grants(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Vec<ChannelSharePermission>, Self::Error>> + Send;
    /// Change channel grants while the pipeline is live; false when it is not.
    fn update_channel_grants(
        &self,
        id: Uuid,
        grants: &[UpdateChannelSharePermission],
    ) -> impl Future<Output = Result<bool, Self::Error>> + Send;
}

/// Pipeline use cases for HTTP and other driving adapters.
pub trait PipelineService: Send + Sync + 'static {
    /// Read a saved board's order through pipeline access and lifecycle checks.
    fn view_positions(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        view: ViewId,
    ) -> impl Future<Output = Result<Vec<CardPosition>, PipelineError>> + Send;
    /// Create for the authenticated team member.
    fn create(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
        input: CreatePipeline,
    ) -> impl Future<Output = Result<AccessiblePipeline, PipelineError>> + Send;
    /// Make the pipeline for another CRM's import `request`, with the
    /// import's `stages` and `fields`, all in one transaction; or return the
    /// one the request made before, untouched, or
    /// [`ImportedPipeline::Unavailable`] once it was deleted or trashed. A
    /// caller no longer in the request's team is refused.
    fn import_pipeline(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        input: CreatePipeline,
        request: ImportRequest,
        stages: Vec<String>,
        fields: Vec<ProvisionedColumn>,
    ) -> impl Future<Output = Result<ImportedPipeline, PipelineError>> + Send {
        let _ = (team, input, request, stages, fields);
        async { Err(PipelineError::Invalid("This CRM does not take imports.")) }
    }
    /// What another CRM's import `request` made of a pipeline, when it made
    /// one: the pipeline, untouched, or unavailable once deleted, trashed or
    /// no longer visible; `None` while it made none. A caller no longer in
    /// the request's team is refused.
    fn imported_pipeline(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> impl Future<Output = Result<Option<ImportedPipeline>, PipelineError>> + Send {
        let _ = (team, request);
        async { Err(PipelineError::Invalid("This CRM does not take imports.")) }
    }
    /// Reserve another CRM's import `request` for an entry (row) of a
    /// pipeline, or read the receipt it was reserved with before. A caller no
    /// longer in the request's team, or without CRM access, is refused before
    /// anything is written.
    fn reserve_import_entry(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> impl Future<Output = Result<ImportReceipt, PipelineError>> + Send {
        let _ = (team, request);
        async { Err(PipelineError::Invalid("This CRM does not take imports.")) }
    }
    /// The receipt another CRM's import `request` for a pipeline entry was
    /// reserved with, if it was. A caller no longer in the request's team, or
    /// without CRM access, is refused.
    fn read_import_entry(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> impl Future<Output = Result<Option<ImportReceipt>, PipelineError>> + Send {
        let _ = (team, request);
        async { Err(PipelineError::Invalid("This CRM does not take imports.")) }
    }
    /// The pipeline receipt `request` made, read without a membership check
    /// of its own (only the request's team is checked), for a call whose
    /// check already ran: a receipt goes only with its team, so `None` after
    /// this call made the pipeline means the team was deleted.
    fn reread_import_pipeline(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> impl Future<Output = Result<Option<ImportReceipt>, PipelineError>> + Send {
        let _ = (team, request);
        async { Err(PipelineError::Invalid("This CRM does not take imports.")) }
    }
    /// [`Self::read_import_entry`] without a membership check of its own, for
    /// a replay within a call whose check already ran: a refusal of that
    /// call keeps its one classification instead of a second read's.
    fn reread_import_entry(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> impl Future<Output = Result<Option<ImportReceipt>, PipelineError>> + Send {
        let _ = (team, request);
        async { Err(PipelineError::Invalid("This CRM does not take imports.")) }
    }
    /// [`Self::apply_ops`] for an import `request`'s entry `record_id` (its
    /// reserved row id): the rows and the request's receipt commit in one
    /// transaction, under the pipeline's write lock and the receipt's row
    /// lock. When another write made the entry first, nothing is written and
    /// its receipt is returned.
    fn apply_import_entry(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        acting_bot: Option<BotId>,
        batch: OpBatch,
        request: ImportRequest,
        record_id: Uuid,
    ) -> impl Future<Output = Result<ImportEntryWrite, PipelineError>> + Send {
        let _ = (receipt, acting_bot, batch, request, record_id);
        async { Err(PipelineError::Invalid("This CRM does not take imports.")) }
    }
    /// Visible, live pipelines of this CRM.
    fn list(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<Vec<AccessiblePipeline>, PipelineError>> + Send;
    /// The caller's own trashed pipelines in this CRM, which only their owner
    /// restores, most recently trashed first, at most [`MAX_TRASHED_PIPELINES`].
    fn trashed(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<Vec<AccessiblePipeline>, PipelineError>> + Send;
    /// Rows referencing these companies or contacts, from the live pipelines
    /// of that record type the viewer can see. Pipeline grants are the whole
    /// boundary: the rows are what those pipelines already show the viewer.
    fn entries(
        &self,
        viewer: &MacroUserIdStr<'static>,
        record_type: PipelineRecordType,
        records: &[Uuid],
    ) -> impl Future<Output = Result<Vec<PipelineEntry>, PipelineError>> + Send;
    /// Rows of the live pipelines the viewer can open whose cells reference
    /// one of `entity_ids` of `kind` (a project's Referenced by), at most
    /// [`MAX_REFERENCING_PIPELINE_ROWS`] for each id. Pipeline grants are the
    /// whole boundary, as for [`entries`](Self::entries).
    fn rows_referencing(
        &self,
        viewer: &MacroUserIdStr<'static>,
        kind: databases_types::EntityKind,
        entity_ids: &[String],
    ) -> impl Future<Output = Result<Vec<PipelineRowReference>, PipelineError>> + Send;
    /// Read a pipeline by identity.
    fn get(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<AccessiblePipeline, PipelineError>> + Send;
    /// Read the pipeline's schema through its own access boundary.
    fn table(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<TableDetail, PipelineError>> + Send;
    /// Read pipeline records, without database app or Soup access.
    fn rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        after: Option<RowId>,
    ) -> impl Future<Output = Result<StorageRows, PipelineError>> + Send;
    /// Query pipeline rows with the shared database filter and sort semantics.
    fn query_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        query: StorageRowsQuery,
    ) -> impl Future<Output = Result<StorageRows, PipelineError>> + Send;
    /// Read committed stored cells for replay checks and write comparisons, without
    /// computed activity. Lock contention is retriable, as for an import resume.
    fn read_stored_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[RowId],
    ) -> impl Future<Output = Result<Vec<StorageRow>, PipelineError>> + Send;
    /// The cells of those of `rows` that are this pipeline's, in row order.
    fn read_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[RowId],
    ) -> impl Future<Output = Result<Vec<StorageRow>, PipelineError>> + Send;
    /// This pipeline's rows whose primary column references one of
    /// `records`, in row order.
    fn record_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        records: &[Uuid],
    ) -> impl Future<Output = Result<Vec<PipelineReference>, PipelineError>> + Send;
    /// The companies or contacts among `records` that this pipeline's rows
    /// reference, named for its viewer. The pipeline grant stands in for the
    /// viewer's CRM access and nothing else: the viewer must still belong to
    /// the record's team, and a member sees no hidden record. Records the
    /// pipeline does not reference are left out, and the records themselves
    /// still open only with CRM access.
    fn record_previews(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        records: &[Uuid],
    ) -> impl Future<Output = Result<Vec<PipelineRecord>, PipelineError>> + Send;
    /// The companies or contacts `rows` track, named as
    /// [`Self::record_previews`] names them. The rows are ones the caller read
    /// from this pipeline through the receipt, so their references need no
    /// second check, whatever their number.
    fn row_records(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[&StorageRow],
    ) -> impl Future<Output = Result<Vec<PipelineRecord>, PipelineError>> + Send;
    /// [`Self::row_records`] paired with ascending 1-based display-name ranks
    /// from the same read snapshot, so sorted workflow payloads always match
    /// the names they return.
    fn ranked_row_records(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[&StorageRow],
    ) -> impl Future<Output = Result<records::RankedPipelineRecords, PipelineError>> + Send {
        async move {
            let named = self.row_records(receipt, rows).await?;
            Ok(records::RankedPipelineRecords {
                records: named,
                ranks: HashMap::new(),
            })
        }
    }
    /// The companies or contacts `entries` track, named as
    /// [`Self::record_previews`] names them. [`Self::entries`] already read
    /// the references and the viewer's grant on each pipeline holding them.
    fn entry_records(
        &self,
        viewer: &MacroUserIdStr<'static>,
        record_type: PipelineRecordType,
        entries: &[PipelineEntry],
    ) -> impl Future<Output = Result<Vec<PipelineRecord>, PipelineError>> + Send;

    /// Validate pipeline policy, then use the shared storage operation planner.
    /// `acting_bot` is the agent making the change for the receipt's user,
    /// recorded for attribution only.
    fn apply_ops(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        acting_bot: Option<BotId>,
        batch: OpBatch,
    ) -> impl Future<Output = Result<AppliedOps, PipelineError>> + Send;
    /// Read the rules visible to anyone with pipeline read access.
    fn stage_requirements(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Vec<StageRequirement>, PipelineError>> + Send;
    /// Set required fields for one stage with pipeline edit access.
    fn set_stage_requirement(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        rule: StageRequirement,
    ) -> impl Future<Output = Result<(), PipelineError>> + Send;
    /// Rename pipeline metadata.
    fn rename(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        name: String,
    ) -> impl Future<Output = Result<(), PipelineError>> + Send;
    /// Change team sharing.
    fn share(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        sharing: PipelineSharing,
    ) -> impl Future<Output = Result<(), PipelineError>> + Send;
    /// Owner, team grant and channel recipients, for those who may share it.
    fn share_permissions(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
    ) -> impl Future<Output = Result<SharePermissionV2, PipelineError>> + Send;
    /// Change channel recipients. Like a document, anyone who can edit the
    /// pipeline shares it with people and channels; only the owner changes
    /// team access, through [`Self::share`].
    fn update_share_permissions(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        request: UpdateSharePermissionRequestV2,
    ) -> impl Future<Output = Result<SharePermissionV2, PipelineError>> + Send;
    /// Move to trash or restore.
    fn set_trashed(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        trashed: bool,
    ) -> impl Future<Output = Result<(), PipelineError>> + Send;
}

/// Pipeline policy, composed with the owning database and access services.
pub struct PipelineServiceImpl<Repo, Databases, Access, Stages> {
    repo: Repo,
    databases: Arc<Databases>,
    access: Arc<Access>,
    stages: Stages,
}

/// The pipeline an import just provisioned, read after its commit. Gone by
/// then means deleted with its team (`ImportTeamChanged`) or on its own
/// (`NotFound`).
pub async fn provisioned<R: PipelineRepo>(
    repo: &R,
    team: Uuid,
    id: Uuid,
) -> Result<Pipeline, PipelineError> {
    if let Some(pipeline) = repo.get_many(&[id]).await.map_err(storage)?.pop() {
        return Ok(pipeline);
    }
    Err(if repo.crm_enabled(team).await.map_err(storage)? {
        PipelineError::NotFound
    } else {
        super::model::CrmError::ImportTeamChanged.into()
    })
}

fn storage(error: impl std::error::Error + Send + Sync + 'static) -> PipelineError {
    PipelineError::Storage(rootcause::Report::new(error).into_dynamic())
}

fn actor<T: RequiredPermission>(
    receipt: &EntityAccessReceipt<T>,
) -> Result<MacroUserIdStr<'static>, PipelineError> {
    match receipt.auth() {
        EntityAccessAuth::Authenticated(user) => Ok(user.clone()),
        _ => Err(PipelineError::Invalid("An authenticated user is required")),
    }
}

fn name(input: &str) -> Result<String, PipelineError> {
    let input = input.trim();
    if input.is_empty() || input.chars().count() > 200 {
        return Err(PipelineError::Invalid(
            "Use a pipeline name between 1 and 200 characters",
        ));
    }
    Ok(input.to_string())
}

impl<R: PipelineRepo, D, A, S> PipelineServiceImpl<R, D, A, S> {
    /// Compose the service from domain capabilities.
    pub fn new(repo: R, databases: Arc<D>, access: Arc<A>, stages: S) -> Self {
        Self {
            repo,
            databases,
            access,
            stages,
        }
    }

    /// The receipt's pipeline, refused once it is trashed.
    async fn live_pipeline(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Pipeline, PipelineError> {
        let pipeline = self.pipeline(receipt).await?;
        if pipeline.trashed_at.is_some() {
            return Err(PipelineError::NotFound);
        }
        Ok(pipeline)
    }

    /// `records`, which the receipt's pipeline references, named as its
    /// viewer may see them.
    async fn named_records(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        record_type: PipelineRecordType,
        records: &[Uuid],
    ) -> Result<Vec<PipelineRecord>, PipelineError> {
        if records.is_empty() {
            return Ok(Vec::new());
        }
        let viewer = actor(receipt)?;
        self.repo
            .record_names(record_type, viewer.as_ref(), records)
            .await
            .map_err(storage)
    }

    async fn pipeline<T: RequiredPermission>(
        &self,
        receipt: &EntityAccessReceipt<T>,
    ) -> Result<Pipeline, PipelineError> {
        if receipt.entity().entity_type != EntityType::CrmPipeline {
            return Err(PipelineError::NotFound);
        }
        let id = receipt
            .entity()
            .entity_id
            .parse()
            .map_err(|_| PipelineError::NotFound)?;
        self.repo
            .get_many(&[id])
            .await
            .map_err(storage)?
            .pop()
            .ok_or(PipelineError::NotFound)
    }
}

/// Build the initial schema without performing I/O. Callers validate the name.
/// `labels` are a tracked pipeline's stages.
pub(crate) fn pipeline_blueprint(
    team_id: Uuid,
    creator: MacroUserIdStr<'static>,
    input: CreatePipeline,
    labels: Vec<String>,
) -> PipelineBlueprint {
    let id = macro_uuid::generate_uuid_v7();
    let primary_column_id = ColumnId::generate();
    // Only a pipeline that tracks a record holds deals; a generic one is a free-form table.
    let (mut columns, commercial_fields) = match input.record_type {
        Some(record_type) => {
            let mut columns = tracked_columns(primary_column_id, record_type, labels);
            let commercial_fields = super::pipeline_commercial::provision(&mut columns);
            (columns, commercial_fields)
        }
        None => (generic_columns(primary_column_id), Default::default()),
    };
    let last_activity_column_id =
        (input.record_type == Some(PipelineRecordType::Company)).then(|| {
            let column = activity::column();
            let id = column.id;
            columns.push(column);
            id
        });
    PipelineBlueprint {
        commercial_fields,
        last_activity_column_id,
        id,
        team_id,
        record_type: input.record_type,
        sharing: input.sharing,
        name: input.name,
        creator,
        primary_column_id,
        database: StorageBlueprint {
            id: DatabaseId::generate(),
            table_id: TableId::generate(),
            columns,
        },
        import: None,
    }
}

/// An import request is made for one team; a caller now in another team
/// (their membership changed since the import read it) is refused.
fn check_request_team(
    request: &ImportRequest,
    team: &CrmTeamReceipt<MemberTeamRole>,
) -> Result<(), PipelineError> {
    if request.team_id == team.team_id() {
        Ok(())
    } else {
        Err(super::model::CrmError::ImportTeamChanged.into())
    }
}

/// [`pipeline_blueprint`] for an import request: the pipeline takes the
/// request's reserved id, the import's `stages` in place of the team's, and
/// its `fields`, so the whole pipeline is made in one transaction, which also
/// stamps the request's receipt (`import`, whose reserved record id the
/// pipeline takes).
pub fn import_blueprint(
    team_id: Uuid,
    creator: MacroUserIdStr<'static>,
    input: CreatePipeline,
    stages: Vec<String>,
    fields: Vec<ProvisionedColumn>,
    import: ImportMark,
) -> PipelineBlueprint {
    let mut blueprint = pipeline_blueprint(team_id, creator, input, stages);
    blueprint.id = import.record_id;
    blueprint.database.columns.extend(fields);
    if let Some(activity) = blueprint.last_activity_column_id {
        let name = activity::column_name(
            blueprint
                .database
                .columns
                .iter()
                .filter(|column| column.id != activity)
                .map(|column| column.name.as_str()),
        );
        if let Some(column) = blueprint
            .database
            .columns
            .iter_mut()
            .find(|column| column.id == activity)
        {
            column.name = name;
        }
    }
    blueprint.import = Some(import);
    blueprint
}

impl<R: PipelineRepo, D, A: AccessiblePipelines, S> PipelineServiceImpl<R, D, A, S> {
    /// Check an import request against the caller's current team and their
    /// CRM access in it, before anything is read or reserved.
    async fn authorize_import(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: &ImportRequest,
    ) -> Result<(), PipelineError> {
        check_request_team(request, team)?;
        // One read classifies a member: a second read could see a departure
        // the first did not.
        match team.member_user() {
            Some(user) => Ok(super::auth::import_membership(
                self.repo.current_member_access(user).await?,
                request.team_id,
            )?),
            // A team-scoped bot or an internal caller has no membership.
            None => Ok(team.check_access(&self.repo).await?),
        }
    }

    /// The deal-entry receipt of `request`, if it was reserved.
    async fn deal_receipt(
        &self,
        request: &ImportRequest,
    ) -> Result<Option<ImportReceipt>, PipelineError> {
        match self
            .repo
            .read_import_request(request)
            .await
            .map_err(storage)?
        {
            Some(receipt) if receipt.kind != ImportRecordKind::DealEntry => Err(
                PipelineError::Invalid("This import request already made another kind of record."),
            ),
            receipt => Ok(receipt),
        }
    }

    /// The made receipt of a pipeline `request`, if it made one.
    async fn made_pipeline(
        &self,
        request: &ImportRequest,
    ) -> Result<Option<ImportReceipt>, PipelineError> {
        match self
            .repo
            .read_import_request(request)
            .await
            .map_err(storage)?
        {
            Some(receipt) if receipt.kind != ImportRecordKind::Pipeline => Err(
                PipelineError::Invalid("This import request already made another kind of record."),
            ),
            receipt => Ok(receipt.filter(|receipt| receipt.made)),
        }
    }

    async fn reserve(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<ImportReceipt, PipelineError> {
        match self
            .repo
            .reserve_import_request(request, kind)
            .await
            .map_err(storage)?
        {
            Reservation::Reserved(receipt) => Ok(receipt),
            Reservation::OtherKind => Err(PipelineError::Invalid(
                "This import request already made another kind of record.",
            )),
            Reservation::TeamGone => Err(super::model::CrmError::ImportTeamChanged.into()),
        }
    }

    /// The pipeline an import request made: live with the creator's grant
    /// on it, or unavailable once deleted or trashed.
    async fn imported(
        &self,
        creator: &MacroUserIdStr<'static>,
        team_id: Uuid,
        id: Uuid,
    ) -> Result<ImportedPipeline, PipelineError> {
        let Some(pipeline) = self.repo.get_many(&[id]).await.map_err(storage)?.pop() else {
            return Ok(ImportedPipeline::Unavailable);
        };
        if pipeline.team_id != team_id || pipeline.trashed_at.is_some() {
            return Ok(ImportedPipeline::Unavailable);
        }
        let Some(grant) = self
            .access
            .pipelines_access(creator, &[id])
            .await?
            .get(&id)
            .copied()
        else {
            return Ok(ImportedPipeline::Unavailable);
        };
        Ok(ImportedPipeline::Live {
            pipeline: Box::new(AccessiblePipeline { pipeline, grant }),
            replayed: true,
        })
    }
}

impl<R, D, A, S> PipelineServiceImpl<R, D, A, S>
where
    R: PipelineRepo,
    D: DatabaseStorageService,
    A: EntityAccessService + AccessiblePipelines,
    S: DefaultStageStore,
{
    /// Check a row or schema batch against `receipt`'s pipeline, take the
    /// pipeline's write lock, and fill the batch's defaults and stage rules:
    /// everything before the batch is applied, which the caller does while
    /// holding the returned guard.
    async fn prepare_write(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        acting_bot: Option<BotId>,
        batch: OpBatch,
    ) -> Result<(Pipeline, Viewer, R::Guard, OpBatch), PipelineError> {
        let (pipeline, viewer, guard) = self.guard_write(receipt, acting_bot, &batch, None).await?;
        let batch = self.complete_batch(&pipeline, batch).await?;
        Ok((pipeline, viewer, guard, batch))
    }

    /// Check a row or schema batch against `receipt`'s pipeline and the
    /// records it references, then take the pipeline's write lock.
    async fn guard_write(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        acting_bot: Option<BotId>,
        batch: &OpBatch,
        import_team: Option<Uuid>,
    ) -> Result<(Pipeline, Viewer, R::Guard), PipelineError> {
        use databases_types::{DatabaseOp, TableChange};
        let pipeline = self.pipeline(&receipt).await?;
        for op in &batch.ops {
            let table = match op {
                DatabaseOp::Rows { table, .. } | DatabaseOp::View { table, .. } => *table,
                DatabaseOp::Column { table, .. } => *table,
                DatabaseOp::Table {
                    table,
                    change: TableChange::ReorderColumns { .. },
                } => *table,
                _ => {
                    return Err(PipelineError::Invalid(
                        "A pipeline has one table; customize its columns and records",
                    ));
                }
            };
            if table != pipeline.table_id {
                return Err(PipelineError::NotFound);
            }
        }
        let viewer = Viewer {
            user_id: actor(&receipt)?,
            acting_bot,
        };
        // A pipeline grant does not grant access to the records it references.
        // The editor may reference records from any team they can access.
        let mut references = Vec::new();
        if let Some(record_type) = pipeline.record_type {
            references.extend(primary_references(&pipeline, record_type, batch)?);
            for id in &references {
                self.access
                    .generate_entity_access_receipt::<ViewAccessLevel>(
                        &viewer.user_id,
                        None,
                        &id.to_string(),
                        match record_type {
                            PipelineRecordType::Company => EntityType::CrmCompany,
                            PipelineRecordType::Contact => EntityType::CrmContact,
                        },
                    )
                    .await?;
            }
        }
        let records = pipeline.record_type.map(|record_type| NamedRecords {
            record_type,
            ids: &references,
        });
        let guard = match import_team {
            None => self
                .repo
                .lock_write(pipeline.id, records)
                .await
                .map_err(storage)?
                .into_guard()?,
            Some(team) => match self
                .repo
                .lock_import_write(pipeline.id, team, records)
                .await
                .map_err(storage)?
            {
                ImportWriteLock::Locked(guard) => guard,
                ImportWriteLock::PipelineGone => return Err(PipelineError::NotFound),
                ImportWriteLock::RecordGone => return Err(AccessError::Unauthorized.into()),
                ImportWriteLock::TeamGone => {
                    return Err(super::model::CrmError::ImportTeamChanged.into());
                }
                ImportWriteLock::Contended => {
                    return Err(super::model::CrmError::Contended.into());
                }
            },
        };
        let pipeline = self
            .repo
            .get_many(&[pipeline.id])
            .await
            .map_err(storage)?
            .pop()
            .ok_or(PipelineError::NotFound)?;
        Ok((pipeline, viewer, guard))
    }

    /// Fill a guarded batch's commercial defaults and check it against the
    /// pipeline's stage rules.
    async fn complete_batch(
        &self,
        pipeline: &Pipeline,
        mut batch: OpBatch,
    ) -> Result<OpBatch, PipelineError> {
        activity::validate_writes(pipeline.last_activity_column_id, &batch)?;
        // Insert defaults come first so they can satisfy a stage's required fields.
        // The table read for them also serves the stage rules.
        let mut table = None;
        if pipeline.commercial_fields.has_system_fields() {
            let loaded = self.pipeline_table(pipeline).await?;
            pipeline
                .commercial_fields
                .prepare(&loaded, &mut batch, &pipeline.default_currency)?;
            table = Some(loaded);
        }
        self.validate_stage_requirements(pipeline, table, &mut batch)
            .await?;
        Ok(batch)
    }
}

/// Reads of a pipeline a moving table gets before the read fails.
const PIPELINE_READS: usize = 3;

/// The pipelines a read across several answers from, as last read, and the
/// rows read from each one's table.
struct ReadTables {
    pipelines: HashMap<Uuid, Pipeline>,
    tables: HashMap<TableId, StorageTableRows>,
}

/// Reads take the pipeline's lifecycle lock only to wait out a write in
/// progress, never through the read: an edit would wait for every read
/// holding it. A read keeps one version by reading again when a write moved
/// the table under it, and fails as a conflict when writes keep moving it, as
/// a read of any database does.
impl<R, D, A, S> PipelineServiceImpl<R, D, A, S>
where
    R: PipelineRepo,
    D: DatabaseStorageTransactions<Transaction = R::Guard>,
{
    /// Fail when the pipeline is gone or trashed, once a write in progress on
    /// it has finished.
    async fn wait_live(&self, pipeline: Uuid) -> Result<(), PipelineError> {
        self.repo
            .lock_live(pipeline)
            .await
            .map_err(storage)?
            .ok_or(PipelineError::NotFound)?;
        Ok(())
    }

    /// The live pipeline a read answers from, with its activity column.
    async fn readable(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Pipeline, PipelineError> {
        let pipeline = self
            .with_activity_column(self.pipeline(receipt).await?)
            .await;
        self.wait_live(pipeline.id).await?;
        Ok(pipeline)
    }

    /// Runs `read` until no write moves the pipeline's table during it.
    #[tracing::instrument(name = "crm.pipeline.read_at_one_version", skip_all, fields(pipeline_id = %pipeline.id, reads = tracing::field::Empty), err)]
    async fn at_one_version<T, F>(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        mut pipeline: Pipeline,
        read: impl Fn(Pipeline) -> F,
    ) -> Result<T, PipelineError>
    where
        F: Future<Output = Result<T, PipelineError>>,
    {
        let mut reads = 0;
        let answer = loop {
            reads += 1;
            let before = self.table_version(&pipeline).await?;
            // A concurrent first reader's upgrade can commit after ours
            // failed; it moves the table, so reading after `before` sees it.
            if pipeline.record_type == Some(PipelineRecordType::Company)
                && pipeline.last_activity_column_id.is_none()
            {
                pipeline = self.pipeline(receipt).await?;
            }
            let answer = read(pipeline.clone()).await;
            // A page whose `after` row has left the result fails as a conflict
            // with no write behind it, and reading it again cannot help.
            let moved = matches!(
                answer,
                Ok(_) | Err(PipelineError::Database(DatabaseError::VersionConflict))
            ) && self.table_version(&pipeline).await? != before;
            if !moved {
                break answer;
            }
            if reads == PIPELINE_READS {
                break Err(DatabaseError::VersionConflict.into());
            }
        };
        tracing::Span::current().record("reads", reads);
        answer
    }

    async fn table_version(&self, pipeline: &Pipeline) -> Result<TableVersion, PipelineError> {
        self.repo
            .table_version(pipeline.table_id)
            .await
            .map_err(storage)?
            .ok_or(PipelineError::NotFound)
    }

    /// The pipelines of `ids` still live, once a write in progress on any of
    /// them has finished.
    async fn wait_live_many(&self, ids: &[Uuid]) -> Result<Vec<Pipeline>, PipelineError> {
        let (_guard, pipelines) = self.repo.lock_live_many(ids).await.map_err(storage)?;
        Ok(pipelines)
    }

    /// Reads `rows` of each pipeline, as [`Self::at_one_version`] reads one:
    /// a pipeline whose table a write moved during the read is read again,
    /// and has no rows once its table is gone. Returns the pipelines as last
    /// read, and the rows read by table.
    #[tracing::instrument(name = "crm.pipeline.rows_at_one_version", skip_all, fields(pipelines = span_count(pipelines.len()), reads = tracing::field::Empty, reread = tracing::field::Empty), err)]
    async fn rows_at_one_version(
        &self,
        pipelines: Vec<Pipeline>,
        rows: &HashMap<Uuid, Vec<RowId>>,
        viewer: Option<&Viewer>,
    ) -> Result<ReadTables, PipelineError> {
        let mut pending: Vec<Uuid> = pipelines.iter().map(|pipeline| pipeline.id).collect();
        let mut pipelines: HashMap<Uuid, Pipeline> = pipelines
            .into_iter()
            .map(|pipeline| (pipeline.id, pipeline))
            .collect();
        let mut tables = HashMap::with_capacity(pending.len());
        let (mut reads, mut reread) = (0, 0);
        let answer = loop {
            reads += 1;
            let ids: Vec<TableId> = pending.iter().map(|id| pipelines[id].table_id).collect();
            let before = self.repo.table_versions(&ids).await.map_err(storage)?;
            // A concurrent first reader's upgrade can commit after ours read
            // the pipeline; it moves the table, so reading after `before`
            // sees it.
            let legacy: Vec<Uuid> = pending
                .iter()
                .copied()
                .filter(|id| {
                    let pipeline = &pipelines[id];
                    pipeline.record_type == Some(PipelineRecordType::Company)
                        && pipeline.last_activity_column_id.is_none()
                })
                .collect();
            if !legacy.is_empty() {
                for pipeline in self.repo.get_many(&legacy).await.map_err(storage)? {
                    pipelines.insert(pipeline.id, pipeline);
                }
            }
            let read: Vec<_> = pending
                .iter()
                .map(|id| {
                    let pipeline = &pipelines[id];
                    StorageRowsRead {
                        database: pipeline.database_id,
                        table: pipeline.table_id,
                        rows: rows.get(id).cloned().unwrap_or_default(),
                    }
                })
                .collect();
            let mut answered: HashMap<_, _> = self
                .databases
                .storage_tables_rows(&read, viewer)
                .await?
                .into_iter()
                .map(|table| (table.table, table))
                .collect();
            let after = self.repo.table_versions(&ids).await.map_err(storage)?;
            pending.retain(|id| {
                let table = pipelines[id].table_id;
                let Some(version) = after.get(&table) else {
                    return false;
                };
                if before.get(&table) != Some(version) {
                    return true;
                }
                if let Some(read) = answered.remove(&table) {
                    tables.insert(table, read);
                }
                false
            });
            if pending.is_empty() {
                break Ok(ReadTables { pipelines, tables });
            }
            if reads == PIPELINE_READS {
                break Err(DatabaseError::VersionConflict.into());
            }
            reread += pending.len();
        };
        let span = tracing::Span::current();
        span.record("reads", reads);
        span.record("reread", span_count(reread));
        answer
    }
}

impl<R, D, A, S> PipelineService for PipelineServiceImpl<R, D, A, S>
where
    R: PipelineRepo,
    D: DatabaseStorageTransactions<Transaction = R::Guard>,
    A: EntityAccessService + AccessiblePipelines,
    S: DefaultStageStore,
{
    async fn create(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
        input: CreatePipeline,
    ) -> Result<AccessiblePipeline, PipelineError> {
        let name = name(&input.name)?;
        team.check_access(&self.repo).await?;
        let creator = actor(team.receipt())?;
        if !self
            .repo
            .crm_enabled(team.team_id())
            .await
            .map_err(storage)?
        {
            return Err(super::model::CrmError::CrmDisabledForTeam.into());
        }
        // The team's stages describe its sales process, which a generic
        // pipeline makes no assumption about.
        let labels = if input.record_type.is_some() {
            DefaultStages::from_stored(self.stages.default_stages(&team).await?).labels()
        } else {
            Vec::new()
        };
        let blueprint = pipeline_blueprint(
            team.team_id(),
            creator.clone(),
            CreatePipeline { name, ..input },
            labels,
        );
        let id = blueprint.id;
        if self.repo.create(&blueprint).await.map_err(storage)? != PipelineCreated::Created {
            return Err(PipelineError::Invalid("The pipeline was not created."));
        }
        let pipeline = self
            .repo
            .get_many(&[id])
            .await
            .map_err(storage)?
            .pop()
            .ok_or(PipelineError::NotFound)?;
        Ok(AccessiblePipeline {
            pipeline,
            grant: AccessLevel::Owner,
        })
    }

    async fn imported_pipeline(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> Result<Option<ImportedPipeline>, PipelineError> {
        self.authorize_import(team, &request).await?;
        let Some(receipt) = self.made_pipeline(&request).await? else {
            return Ok(None);
        };
        let creator = actor(team.receipt())?;
        self.imported(&creator, team.team_id(), receipt.record_id)
            .await
            .map(Some)
    }

    async fn reserve_import_entry(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> Result<ImportReceipt, PipelineError> {
        self.authorize_import(team, &request).await?;
        self.reserve(&request, ImportRecordKind::DealEntry).await
    }

    async fn reread_import_pipeline(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> Result<Option<ImportReceipt>, PipelineError> {
        check_request_team(&request, team)?;
        self.made_pipeline(&request).await
    }

    async fn reread_import_entry(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> Result<Option<ImportReceipt>, PipelineError> {
        check_request_team(&request, team)?;
        self.deal_receipt(&request).await
    }

    async fn read_import_entry(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> Result<Option<ImportReceipt>, PipelineError> {
        self.authorize_import(team, &request).await?;
        self.deal_receipt(&request).await
    }

    #[tracing::instrument(name = "crm.import.entry_write", skip_all, fields(request_id = %request.id, outcome = tracing::field::Empty))]
    async fn apply_import_entry(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        acting_bot: Option<BotId>,
        batch: OpBatch,
        request: ImportRequest,
        record_id: Uuid,
    ) -> Result<ImportEntryWrite, PipelineError> {
        // A refusal before the guard (a record no longer visible) does not
        // stand when another write made the entry meanwhile.
        let (pipeline, viewer, mut guard) = match self
            .guard_write(receipt, acting_bot, &batch, Some(request.team_id))
            .await
        {
            Ok(guarded) => guarded,
            Err(error) => {
                return match self
                    .repo
                    .read_import_request(&request)
                    .await
                    .map_err(storage)?
                    .filter(|current| {
                        current.made
                            && current.kind == ImportRecordKind::DealEntry
                            && current.record_id == record_id
                    }) {
                    Some(current) => Ok(ImportEntryWrite::Made(current)),
                    None => Err(error),
                };
            }
        };
        if pipeline.team_id != request.team_id {
            return Err(PipelineError::Invalid(
                "The pipeline is not in the team the import was planned for.",
            ));
        }
        let locked = self
            .repo
            .lock_import_request_in(&mut guard, &request)
            .await
            .map_err(storage)?;
        let LockedImportRequest::Locked(current) = locked else {
            return Err(super::model::CrmError::Contended.into());
        };
        let current = current
            .filter(|current| {
                current.kind == ImportRecordKind::DealEntry && current.record_id == record_id
            })
            .ok_or(PipelineError::Invalid(
                "The import request was not reserved for this entry.",
            ))?;
        let span = tracing::Span::current();
        // Before the create-only defaults and stage rules, which may have
        // changed since the write that made it.
        if current.made {
            span.record("outcome", "already_made");
            return Ok(ImportEntryWrite::Made(current));
        }
        let batch = self.complete_batch(&pipeline, batch).await?;
        let member = viewer.user_id.as_ref().to_owned();
        let applied = self
            .databases
            .apply_storage_ops_in(&mut guard, pipeline.database_id, viewer, batch)
            .await?;
        // After every wait of the write, before it commits: one locked read
        // decides the member, as for companies, contacts and pipelines. A
        // refusal drops the guard, rolling the rows back.
        match self
            .repo
            .lock_member_in(&mut guard, &member)
            .await
            .map_err(storage)?
        {
            LockedMember::Current(current) => {
                super::auth::import_membership(current, request.team_id)?;
            }
            LockedMember::Contended => return Err(super::model::CrmError::Contended.into()),
        }
        let mark = ImportMark {
            request,
            record_id,
            completed: true,
            member: Some(member),
        };
        // The receipt is locked, so only this write can stamp it.
        if !self
            .repo
            .mark_import_in(&mut guard, &mark)
            .await
            .map_err(storage)?
        {
            return Err(PipelineError::Invalid(
                "The import request was not reserved for this entry.",
            ));
        }
        self.repo.commit_write(guard).await.map_err(storage)?;
        span.record("outcome", "created");
        Ok(ImportEntryWrite::Added(applied))
    }

    #[tracing::instrument(name = "crm.import.pipeline", skip_all, fields(team_id = %team.team_id(), request_id = %request.id, outcome = tracing::field::Empty))]
    async fn import_pipeline(
        &self,
        team: &CrmTeamReceipt<MemberTeamRole>,
        input: CreatePipeline,
        request: ImportRequest,
        stages: Vec<String>,
        fields: Vec<ProvisionedColumn>,
    ) -> Result<ImportedPipeline, PipelineError> {
        let imported = async {
            self.authorize_import(team, &request).await?;
            let creator = actor(team.receipt())?;
            // What the request made comes before any check of this call's
            // input, which describes a pipeline to make.
            if let Some(receipt) = self.made_pipeline(&request).await? {
                return self
                    .imported(&creator, team.team_id(), receipt.record_id)
                    .await;
            }
            if input.record_type.is_none() {
                return Err(PipelineError::Invalid(
                    "An imported pipeline tracks companies or contacts.",
                ));
            }
            let name = name(&input.name)?;
            if !self
                .repo
                .crm_enabled(team.team_id())
                .await
                .map_err(storage)?
            {
                // The request's team was deleted since its preflight.
                return Err(super::model::CrmError::ImportTeamChanged.into());
            }
            let receipt = self.reserve(&request, ImportRecordKind::Pipeline).await?;
            if receipt.made {
                return self
                    .imported(&creator, team.team_id(), receipt.record_id)
                    .await;
            }
            let blueprint = import_blueprint(
                team.team_id(),
                creator.clone(),
                CreatePipeline { name, ..input },
                stages,
                fields,
                ImportMark {
                    request,
                    record_id: receipt.record_id,
                    completed: true,
                    member: team.member_user().map(str::to_owned),
                },
            );
            let refusal = match self.repo.create(&blueprint).await {
                Ok(PipelineCreated::Created) => None,
                Ok(PipelineCreated::Refused(refusal)) => Some(Ok(refusal)),
                Err(error) => Some(Err(error)),
            };
            if let Some(refusal) = refusal {
                // Another write for the same request made it first: its
                // stamp, or its pipeline id, rolled this one back.
                if self.made_pipeline(&request).await?.is_some() {
                    return self
                        .imported(&creator, team.team_id(), receipt.record_id)
                        .await;
                }
                return Err(match refusal {
                    Ok(ImportRefusal::TeamChanged) => {
                        super::model::CrmError::ImportTeamChanged.into()
                    }
                    Ok(ImportRefusal::AccessDenied) => super::model::CrmError::AccessDenied.into(),
                    Ok(ImportRefusal::Contended) => super::model::CrmError::Contended.into(),
                    Ok(ImportRefusal::AlreadyMade) => PipelineError::Invalid(
                        "The import request was not reserved for this pipeline.",
                    ),
                    Err(error) => storage(error),
                });
            }
            let pipeline = provisioned(&self.repo, team.team_id(), blueprint.id).await?;
            Ok(ImportedPipeline::Live {
                pipeline: Box::new(AccessiblePipeline {
                    pipeline,
                    grant: AccessLevel::Owner,
                }),
                replayed: false,
            })
        }
        .await;
        let span = tracing::Span::current();
        match &imported {
            Ok(ImportedPipeline::Live {
                replayed: false, ..
            }) => span.record("outcome", "created"),
            Ok(ImportedPipeline::Live { .. }) => span.record("outcome", "replayed"),
            Ok(ImportedPipeline::Unavailable) => span.record("outcome", "unavailable"),
            Err(error) => {
                tracing::error!(
                    error.kind = error.import_error_kind(),
                    "the pipeline import failed"
                );
                span.record("outcome", "failed")
            }
        };
        imported
    }

    async fn list(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<AccessiblePipeline>, PipelineError> {
        let user = actor(team.receipt())?;
        let grants: HashMap<_, _> = self
            .access
            .accessible_pipelines(&user)
            .await?
            .into_iter()
            .collect();
        let ids = grants.keys().copied().collect::<Vec<_>>();
        Ok(self
            .repo
            .get_many(&ids)
            .await
            .map_err(storage)?
            .into_iter()
            .filter(|p| p.team_id == team.team_id() && p.trashed_at.is_none())
            .map(|pipeline| AccessiblePipeline {
                grant: grants[&pipeline.id],
                pipeline,
            })
            .collect())
    }

    #[tracing::instrument(name = "crm.pipeline.trashed", skip_all, fields(team_id = %team.team_id(), owned = tracing::field::Empty, trashed = tracing::field::Empty), err)]
    async fn trashed(
        &self,
        team: CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<AccessiblePipeline>, PipelineError> {
        let user = actor(team.receipt())?;
        let owned = self
            .access
            .accessible_pipelines(&user)
            .await?
            .into_iter()
            .filter(|(_, grant)| *grant == AccessLevel::Owner)
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        let span = tracing::Span::current();
        span.record("owned", span_count(owned.len()));

        let mut trashed = self
            .repo
            .get_many(&owned)
            .await
            .map_err(storage)?
            .into_iter()
            .filter(|p| p.team_id == team.team_id() && p.trashed_at.is_some())
            .collect::<Vec<_>>();
        trashed.sort_by(|a, b| b.trashed_at.cmp(&a.trashed_at));
        trashed.truncate(MAX_TRASHED_PIPELINES);
        span.record("trashed", span_count(trashed.len()));

        Ok(trashed
            .into_iter()
            .map(|pipeline| AccessiblePipeline {
                grant: AccessLevel::Owner,
                pipeline,
            })
            .collect())
    }

    #[tracing::instrument(name = "crm.pipeline.entries", skip_all, fields(record_type = record_type.as_str(), records = span_count(records.len()), pipelines = tracing::field::Empty, entries = tracing::field::Empty), err)]
    async fn entries(
        &self,
        viewer: &MacroUserIdStr<'static>,
        record_type: PipelineRecordType,
        records: &[Uuid],
    ) -> Result<Vec<PipelineEntry>, PipelineError> {
        if records.is_empty() {
            return Ok(Vec::new());
        }
        // Filter requested record IDs to those `viewer` may actually read so
        // callers cannot probe whether another member's private company or
        // contact has rows in a shared pipeline.
        let visible_records: Vec<Uuid> = self
            .repo
            .record_names(record_type, viewer.as_ref(), records)
            .await
            .map_err(storage)?
            .into_iter()
            .map(|record| record.id)
            .collect();
        if visible_records.is_empty() {
            return Ok(Vec::new());
        }
        // Starts from the records, so a record in no pipeline costs one read
        // and the viewer's other pipelines are never read.
        let references = self
            .repo
            .referencing_rows(record_type, &visible_records, None)
            .await
            .map_err(storage)?;
        let mut holders: Vec<_> = references.iter().map(|r| r.pipeline_id).collect();
        holders.dedup();
        let grants = if holders.is_empty() {
            HashMap::new()
        } else {
            self.access.pipelines_access(viewer, &holders).await?
        };
        holders.retain(|id| grants.contains_key(id));
        tracing::Span::current().record("pipelines", span_count(holders.len()));
        if holders.is_empty() {
            return Ok(Vec::new());
        }
        // A pipeline trashed since the lookup has no entries. The pipelines
        // are not held through the read, which an edit to any of them would
        // wait for: each keeps its schema and cells at one version instead.
        // `referencing_rows` already kept pipelines of `record_type`, which is
        // set when a pipeline is created and never changes.
        let live = self.wait_live_many(&holders).await?;
        let rows: HashMap<Uuid, Vec<RowId>> = references
            .chunk_by(|a, b| a.pipeline_id == b.pipeline_id)
            .filter_map(|group| {
                let rows = group.iter().map(|r| r.row_id).collect();
                Some((group.first()?.pipeline_id, rows))
            })
            .collect();
        let db_viewer = Viewer {
            user_id: viewer.clone(),
            acting_bot: None,
        };
        let ReadTables {
            pipelines,
            mut tables,
        } = self
            .rows_at_one_version(live, &rows, Some(&db_viewer))
            .await?;
        let groups: Vec<_> = references
            .chunk_by(|a, b| a.pipeline_id == b.pipeline_id)
            .filter_map(|group| {
                let pipeline = pipelines.get(&group.first()?.pipeline_id)?;
                let grant = *grants.get(&pipeline.id)?;
                Some((pipeline, grant, group))
            })
            .collect();
        let mut entries = Vec::with_capacity(references.len());
        let activity_request = Arc::new(activity::CompanyActivityRequest::new(
            &self.repo,
            viewer.as_ref(),
            None,
        ));
        for (pipeline, grant, group) in groups {
            let Some(mut table) = tables.remove(&pipeline.table_id) else {
                continue;
            };
            activity::decorate_columns(pipeline, &mut table.columns);
            let projection =
                activity::CompanyActivity::for_pipeline(activity_request.clone(), pipeline);
            table.project(&projection).await?;
            let cells: HashMap<_, _> = table
                .rows
                .into_iter()
                .map(|row| (row.row_id, row.cells))
                .collect();
            let shared = Arc::new(AccessiblePipeline {
                pipeline: pipeline.clone(),
                grant,
            });
            let columns: Arc<[ColumnDetail]> = table.columns.into();
            entries.extend(group.iter().filter_map(|reference| {
                // The reference was found before the read. A row whose record
                // changed since then no longer tracks this one, and naming
                // the record through it would name one the pipeline dropped.
                let row_cells = cells.get(&reference.row_id)?;
                let current = records::record_id(row_cells.get(&pipeline.primary_column_id));
                if current != Some(reference.record_id) {
                    return None;
                }
                Some(PipelineEntry {
                    row_id: reference.row_id,
                    record_id: reference.record_id,
                    pipeline: shared.clone(),
                    columns: columns.clone(),
                    cells: row_cells.clone(),
                })
            }));
        }
        tracing::Span::current().record("entries", span_count(entries.len()));
        Ok(entries)
    }

    #[tracing::instrument(
        name = "crm.pipeline.rows_referencing",
        skip_all,
        fields(
            kind = kind.name(),
            entities = span_count(entity_ids.len()),
            pipelines = tracing::field::Empty,
            rows = tracing::field::Empty,
        ),
        err
    )]
    async fn rows_referencing(
        &self,
        viewer: &MacroUserIdStr<'static>,
        kind: databases_types::EntityKind,
        entity_ids: &[String],
    ) -> Result<Vec<PipelineRowReference>, PipelineError> {
        if entity_ids.is_empty() {
            return Ok(Vec::new());
        }
        // Starts from the references, as `entries` does, so only the
        // pipelines holding a match are checked and read.
        let matches = self
            .repo
            .rows_referencing(kind, entity_ids, MAX_REFERENCING_PIPELINE_CANDIDATES)
            .await
            .map_err(storage)?;
        let mut holders: Vec<Uuid> = matches.iter().map(|row| row.pipeline_id).collect();
        holders.sort_unstable();
        holders.dedup();
        let grants = if holders.is_empty() {
            HashMap::new()
        } else {
            self.access.pipelines_access(viewer, &holders).await?
        };
        holders.retain(|id| grants.contains_key(id));
        tracing::Span::current().record("pipelines", span_count(holders.len()));
        if holders.is_empty() {
            return Ok(Vec::new());
        }
        let pipelines: HashMap<Uuid, Pipeline> = self
            .repo
            .get_many(&holders)
            .await
            .map_err(storage)?
            .into_iter()
            .filter(|pipeline| pipeline.trashed_at.is_none())
            .map(|pipeline| (pipeline.id, pipeline))
            .collect();
        // The cap counts only rows the viewer can open, in the repository's
        // order, for each referenced entity.
        let mut listed: HashMap<String, usize> = HashMap::new();
        let rows: Vec<PipelineRowReference> = matches
            .into_iter()
            .filter(|row| pipelines.contains_key(&row.pipeline_id))
            .filter(|row| {
                let count = listed.entry(row.referenced_id.clone()).or_default();
                *count += 1;
                *count <= MAX_REFERENCING_PIPELINE_ROWS
            })
            .filter_map(|row| {
                let pipeline = pipelines.get(&row.pipeline_id)?;
                Some(PipelineRowReference {
                    referenced_id: row.referenced_id,
                    row_id: row.row_id,
                    pipeline_id: pipeline.id,
                    pipeline_name: pipeline.name.clone(),
                    record_type: pipeline.record_type,
                    record_id: row.record_id.filter(|_| pipeline.record_type.is_some()),
                    title: row.title.filter(|_| pipeline.record_type.is_none()),
                })
            })
            .collect();
        tracing::Span::current().record("rows", span_count(rows.len()));
        Ok(rows)
    }

    async fn get(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<AccessiblePipeline, PipelineError> {
        let pipeline = self.pipeline(&receipt).await?;
        if pipeline.trashed_at.is_some() {
            return Err(PipelineError::NotFound);
        }
        let grant = match receipt.entity_permission() {
            entity_access_core::models::EntityPermission::AccessLevel { access_level } => {
                *access_level
            }
            _ => AccessLevel::View,
        };
        Ok(AccessiblePipeline { pipeline, grant })
    }

    async fn stage_requirements(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<StageRequirement>, PipelineError> {
        // A rule changes in one transaction, so one read sees whole rules
        // without waiting out an edit, which can hold the pipeline past the
        // lock timeout.
        let pipeline = self.live_pipeline(&receipt).await?;
        self.repo
            .stage_requirements(pipeline.id)
            .await
            .map_err(storage)
    }

    #[tracing::instrument(skip_all, fields(pipeline_id = tracing::field::Empty, stage_column_id = %rule.stage_column_id, stage_id = %rule.stage_id), err)]
    async fn set_stage_requirement(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        rule: StageRequirement,
    ) -> Result<(), PipelineError> {
        let pipeline = self.pipeline(&receipt).await?;
        tracing::Span::current().record("pipeline_id", pipeline.id.to_string());
        let _guard = self
            .repo
            .lock_write(pipeline.id, None)
            .await
            .map_err(storage)?
            .into_guard()?;
        let pipeline = self
            .repo
            .get_many(&[pipeline.id])
            .await
            .map_err(storage)?
            .pop()
            .ok_or(PipelineError::NotFound)?;
        let table = self.pipeline_table(&pipeline).await?;
        requirements::validate_rule(&table, &rule)?;
        self.repo
            .set_stage_requirement(pipeline.id, &rule)
            .await
            .map_err(storage)
    }

    async fn rename(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        input: String,
    ) -> Result<(), PipelineError> {
        let name = name(&input)?;
        let pipeline = self.pipeline(&receipt).await?;
        if pipeline.trashed_at.is_some() {
            return Err(PipelineError::NotFound);
        }
        self.repo.rename(pipeline.id, &name).await.map_err(storage)
    }

    async fn share(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        sharing: PipelineSharing,
    ) -> Result<(), PipelineError> {
        let pipeline = self.pipeline(&receipt).await?;
        if pipeline.trashed_at.is_some() {
            return Err(PipelineError::NotFound);
        }
        self.repo.share(&pipeline, sharing).await.map_err(storage)
    }

    async fn share_permissions(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
    ) -> Result<SharePermissionV2, PipelineError> {
        let pipeline = self.pipeline(&receipt).await?;
        if pipeline.trashed_at.is_some() {
            return Err(PipelineError::NotFound);
        }
        let channels = self
            .repo
            .channel_grants(pipeline.id)
            .await
            .map_err(storage)?;
        Ok(share_permission(&pipeline, channels))
    }

    async fn update_share_permissions(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        request: UpdateSharePermissionRequestV2,
    ) -> Result<SharePermissionV2, PipelineError> {
        let grants = requested_channel_grants(request)?;
        let pipeline = self.pipeline(&receipt).await?;
        if pipeline.trashed_at.is_some()
            || !self
                .repo
                .update_channel_grants(pipeline.id, &grants)
                .await
                .map_err(storage)?
        {
            return Err(PipelineError::NotFound);
        }
        self.share_permissions(receipt).await
    }

    async fn set_trashed(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        trashed: bool,
    ) -> Result<(), PipelineError> {
        let pipeline = self.pipeline(&receipt).await?;
        self.repo
            .set_trashed(pipeline.id, trashed)
            .await
            .map_err(storage)
    }

    #[tracing::instrument(name = "crm.board.positions", skip_all, fields(pipeline_id = %receipt.entity().entity_id, view_id = %view), err)]
    async fn view_positions(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        view: ViewId,
    ) -> Result<Vec<CardPosition>, PipelineError> {
        let pipeline = self.pipeline(&receipt).await?;
        self.wait_live(pipeline.id).await?;
        Ok(self
            .databases
            .storage_view_positions(pipeline.database_id, pipeline.table_id, view)
            .await?)
    }

    async fn table(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<TableDetail, PipelineError> {
        let pipeline = self.readable(&receipt).await?;
        let viewer = match receipt.auth() {
            EntityAccessAuth::Authenticated(user) => Some(Viewer {
                user_id: user.clone(),
                acting_bot: None,
            }),
            _ => None,
        };
        let viewer = viewer.as_ref();
        let (pipeline, mut table) = self
            .at_one_version(&receipt, pipeline, |pipeline| async move {
                let table = self
                    .databases
                    .storage_tables(pipeline.database_id, viewer)
                    .await?
                    .into_iter()
                    .find(|table| table.table.id == pipeline.table_id)
                    .ok_or(PipelineError::NotFound)?;
                Ok((pipeline, table))
            })
            .await?;
        let editable = matches!(
            receipt.entity_permission(),
            entity_access_core::models::EntityPermission::AccessLevel {
                access_level: AccessLevel::Edit | AccessLevel::Owner
            }
        );
        for column in &mut table.columns {
            column.writable &= editable;
        }
        activity::decorate_columns(&pipeline, &mut table.columns);
        Ok(table)
    }

    async fn rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        after: Option<RowId>,
    ) -> Result<StorageRows, PipelineError> {
        self.query_rows(
            receipt,
            StorageRowsQuery {
                after,
                ..Default::default()
            },
        )
        .await
    }

    async fn query_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        query: StorageRowsQuery,
    ) -> Result<StorageRows, PipelineError> {
        let pipeline = self.readable(&receipt).await?;
        let viewer = actor(&receipt)?;
        let db_viewer = Viewer {
            user_id: viewer.clone(),
            acting_bot: None,
        };
        // One activity request, with its one budget, serves every read of
        // the request; each projects for the pipeline it reads.
        let request = Arc::new(activity::CompanyActivityRequest::new(
            &self.repo,
            viewer.as_ref(),
            Some(pipeline.id),
        ));
        let (request, query, db_viewer) = (&request, &query, &db_viewer);
        self.at_one_version(&receipt, pipeline, |pipeline| async move {
            let projection = activity::CompanyActivity::for_pipeline(request.clone(), &pipeline);
            Ok(self
                .databases
                .storage_rows_projected(
                    pipeline.database_id,
                    pipeline.table_id,
                    Some(db_viewer),
                    query.clone(),
                    &projection,
                )
                .await?)
        })
        .await
    }

    async fn read_stored_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[RowId],
    ) -> Result<Vec<StorageRow>, PipelineError> {
        let pipeline = self.pipeline(&receipt).await?;
        let _guard = self
            .repo
            .lock_live_for_import(pipeline.id)
            .await
            .map_err(storage)?
            .into_guard()?;
        Ok(self
            .databases
            .storage_row_cells(pipeline.database_id, pipeline.table_id, rows)
            .await?)
    }

    async fn read_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[RowId],
    ) -> Result<Vec<StorageRow>, PipelineError> {
        let pipeline = self.readable(&receipt).await?;
        let viewer = actor(&receipt)?;
        let db_viewer = Viewer {
            user_id: viewer.clone(),
            acting_bot: None,
        };
        let db_viewer = &db_viewer;
        let (pipeline, mut table) = self
            .at_one_version(&receipt, pipeline, |pipeline| async move {
                let table = self
                    .databases
                    .storage_tables_rows(
                        &[StorageRowsRead {
                            database: pipeline.database_id,
                            table: pipeline.table_id,
                            rows: rows.to_vec(),
                        }],
                        Some(db_viewer),
                    )
                    .await?
                    .pop()
                    .ok_or(PipelineError::NotFound)?;
                Ok((pipeline, table))
            })
            .await?;
        // Activity is not versioned with the table, so it is projected once.
        table
            .project(&activity::CompanyActivity::new(
                &self.repo,
                &pipeline,
                viewer.as_ref(),
            ))
            .await?;
        Ok(table.rows)
    }

    async fn record_rows(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        records: &[Uuid],
    ) -> Result<Vec<PipelineReference>, PipelineError> {
        let pipeline = self.pipeline(&receipt).await?;
        if pipeline.trashed_at.is_some() {
            return Err(PipelineError::NotFound);
        }
        // A generic pipeline's primary cells are text, not references.
        let Some(record_type) = pipeline.record_type else {
            return Ok(Vec::new());
        };
        if records.is_empty() {
            return Ok(Vec::new());
        }
        self.repo
            .referencing_rows(record_type, records, Some(pipeline.id))
            .await
            .map_err(storage)
    }

    #[tracing::instrument(name = "crm.pipeline.record_previews", skip_all, fields(pipeline_id = %receipt.entity().entity_id, requested = span_count(records.len()), referenced = tracing::field::Empty, named = tracing::field::Empty), err)]
    async fn record_previews(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        records: &[Uuid],
    ) -> Result<Vec<PipelineRecord>, PipelineError> {
        let pipeline = self.live_pipeline(&receipt).await?;
        // A generic pipeline's primary cells are text, not references.
        let Some(record_type) = pipeline.record_type else {
            return Ok(Vec::new());
        };
        if records.is_empty() {
            return Ok(Vec::new());
        }

        let mut referenced: Vec<Uuid> = self
            .repo
            .referencing_rows(record_type, records, Some(pipeline.id))
            .await
            .map_err(storage)?
            .into_iter()
            .map(|reference| reference.record_id)
            .collect();
        referenced.sort_unstable();
        referenced.dedup();
        tracing::Span::current().record("referenced", span_count(referenced.len()));

        let named = self
            .named_records(&receipt, record_type, &referenced)
            .await?;
        tracing::Span::current().record("named", span_count(named.len()));
        Ok(named)
    }

    #[tracing::instrument(name = "crm.pipeline.entry_records", skip_all, fields(record_type = record_type.as_str(), entries = span_count(entries.len()), named = tracing::field::Empty), err)]
    async fn entry_records(
        &self,
        viewer: &MacroUserIdStr<'static>,
        record_type: PipelineRecordType,
        entries: &[PipelineEntry],
    ) -> Result<Vec<PipelineRecord>, PipelineError> {
        let mut records: Vec<Uuid> = entries.iter().map(|entry| entry.record_id).collect();
        records.sort_unstable();
        records.dedup();
        if records.is_empty() {
            return Ok(Vec::new());
        }

        let named = self
            .repo
            .record_names(record_type, viewer.as_ref(), &records)
            .await
            .map_err(storage)?;
        tracing::Span::current().record("named", span_count(named.len()));
        Ok(named)
    }

    #[tracing::instrument(name = "crm.pipeline.row_records", skip_all, fields(pipeline_id = %receipt.entity().entity_id, rows = span_count(rows.len()), named = tracing::field::Empty), err)]
    async fn row_records(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[&StorageRow],
    ) -> Result<Vec<PipelineRecord>, PipelineError> {
        let pipeline = self.live_pipeline(&receipt).await?;
        let Some(record_type) = pipeline.record_type else {
            return Ok(Vec::new());
        };
        let mut records: Vec<Uuid> = rows
            .iter()
            .filter_map(|row| records::record_id(row.cells.get(&pipeline.primary_column_id)))
            .collect();
        records.sort_unstable();
        records.dedup();

        let named = self.named_records(&receipt, record_type, &records).await?;
        tracing::Span::current().record("named", span_count(named.len()));
        Ok(named)
    }

    #[tracing::instrument(name = "crm.pipeline.ranked_row_records", skip_all, fields(pipeline_id = %receipt.entity().entity_id, rows = span_count(rows.len()), named = tracing::field::Empty, ranked = tracing::field::Empty), err)]
    async fn ranked_row_records(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        rows: &[&StorageRow],
    ) -> Result<records::RankedPipelineRecords, PipelineError> {
        let pipeline = self.live_pipeline(&receipt).await?;
        let Some(record_type) = pipeline.record_type else {
            return Ok(records::RankedPipelineRecords::default());
        };
        let mut records: Vec<Uuid> = rows
            .iter()
            .filter_map(|row| records::record_id(row.cells.get(&pipeline.primary_column_id)))
            .collect();
        records.sort_unstable();
        records.dedup();
        if records.is_empty() {
            return Ok(records::RankedPipelineRecords::default());
        }
        let viewer = actor(&receipt)?;
        let ranked = self
            .repo
            .ranked_record_names(record_type, viewer.as_ref(), &records)
            .await
            .map_err(storage)?;
        tracing::Span::current().record("named", span_count(ranked.records.len()));
        tracing::Span::current().record("ranked", span_count(ranked.ranks.len()));
        Ok(ranked)
    }

    async fn apply_ops(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        acting_bot: Option<BotId>,
        batch: OpBatch,
    ) -> Result<AppliedOps, PipelineError> {
        let (pipeline, viewer, _guard, batch) =
            self.prepare_write(receipt, acting_bot, batch).await?;
        Ok(self
            .databases
            .apply_storage_ops(pipeline.database_id, viewer, batch)
            .await?)
    }
}
