//! Pipeline use cases addressed the way people talk about a pipeline: entries
//! by the company or contact they track, fields by name, stages by label. A
//! generic pipeline tracks no record, so its entries are addressed by id.
//!
//! Each workflow resolves those names against the pipeline's current schema,
//! then reads and writes through [`PipelineService`], so the pipeline's
//! access, policy and the shared database operations stay the only path to
//! its storage.

mod entries;
mod fields;
mod models;
mod ops;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use databases_core::{
    models::{OpBatch, RowId, TableVersion, Viewer},
    storage::{StorageRow, StorageRowsQuery},
};
use databases_types::{
    CellValue, CellWrite, ColumnChange, DatabaseOp, EntityRef, OpResult, RowChange, RowChanges,
    RowsChange, RowsResult,
};
use entity_access_core::{
    models::{
        AccessError, EditAccessLevel, Entity, EntityAccessReceipt, EntityPermission, EntityType,
        MemberTeamRole, OwnerAccessLevel, RequiredPermission, ViewAccessLevel,
    },
    ports::EntityAccessService,
};
use uuid::Uuid;

use super::{
    auth::{CrmTeamReceipt, import_access},
    import_requests::ImportRequest,
    model::CrmError,
    pipelines::{
        CreatePipeline, ImportEntryWrite, ImportedPipeline, PipelineError, PipelineRecordType,
        PipelineService,
        records::{PipelineRecord, record_id},
    },
    service::CrmService,
};

pub use fields::{FieldInput, FieldKind, FieldValue, NewFieldKind, PipelineField};
pub use models::{
    AddedEntries, EntryAddition, EntryQuery, EntryTarget, EntryUpdate, FieldChange, FieldTotal,
    FoundEntries, ImportedEntry, ImportedPipelineOverview, MAX_SCANNED_ROWS, NewField, NewPipeline,
    OptionCounts, PipelineEdit, PipelineEntryView, PipelineOverview, PipelineViewSort,
    RecordEntries, RecordTarget, RemovedEntries, UpdatedEntries, UpdatedEntry, WorkflowError,
};

use entries::{
    currencies, entry_view, field_values, matches_search, option_counts, totals, value_of,
};
use ops::{STAGE_FIELD, add_field, add_options, cells, provisioned_field, select_field};

/// Pipeline workflows for a viewer, who may be an agent acting for a user.
pub trait PipelineWorkflowService: Send + Sync + 'static {
    /// The viewer's live pipelines with their fields.
    fn pipelines(
        &self,
        viewer: &Viewer,
    ) -> impl Future<Output = Result<Vec<PipelineOverview>, WorkflowError>> + Send;

    /// Entries of one pipeline matching `query`.
    fn find(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        query: EntryQuery,
    ) -> impl Future<Output = Result<FoundEntries, WorkflowError>> + Send;

    /// Entries of every pipeline the viewer can see whose company or contact,
    /// or in a generic pipeline text field, matches `search`, at most `limit`
    /// per pipeline; pipelines without a match are left out.
    fn search_entries(
        &self,
        viewer: &Viewer,
        search: &str,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<RecordEntries>, WorkflowError>> + Send;

    /// Every entry tracking one of `records`, across the viewer's pipelines.
    fn record_entries(
        &self,
        viewer: &Viewer,
        records: &[Uuid],
    ) -> impl Future<Output = Result<Vec<RecordEntries>, WorkflowError>> + Send;

    /// Add entries; a record already in the pipeline is added again only
    /// when `allow_duplicates`. A generic pipeline's entries name no record,
    /// so each is a new row.
    fn add(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        additions: Vec<EntryAddition>,
        allow_duplicates: bool,
    ) -> impl Future<Output = Result<AddedEntries, WorkflowError>> + Send;

    /// Set fields of entries, refused if the table moved past `base_version`.
    fn update(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        updates: Vec<EntryUpdate>,
        base_version: Option<TableVersion>,
    ) -> impl Future<Output = Result<UpdatedEntries, WorkflowError>> + Send;

    /// Delete entries; their companies and contacts stay in the CRM.
    fn remove(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        targets: Vec<EntryTarget>,
    ) -> impl Future<Output = Result<RemovedEntries, WorkflowError>> + Send;

    /// Create a pipeline, then set its stages and add its fields.
    fn create(
        &self,
        viewer: &Viewer,
        input: NewPipeline,
    ) -> impl Future<Output = Result<PipelineOverview, WorkflowError>> + Send;

    /// Make the pipeline for another CRM's import `request`, with its stages
    /// and fields, in one transaction; or return the one the request made
    /// before, untouched, or unavailable once it was deleted or trashed.
    fn import_pipeline(
        &self,
        viewer: &Viewer,
        input: NewPipeline,
        request: ImportRequest,
    ) -> impl Future<Output = Result<ImportedPipelineOverview, WorkflowError>> + Send {
        let _ = (viewer, input, request);
        async {
            Err(WorkflowError::Invalid(
                "This CRM does not take imports.".into(),
            ))
        }
    }

    /// What an import `request` made of a pipeline, when it made one: the
    /// pipeline, untouched, or unavailable once deleted or trashed; `None`
    /// while it made none.
    fn imported_pipeline(
        &self,
        viewer: &Viewer,
        request: ImportRequest,
    ) -> impl Future<Output = Result<Option<ImportedPipelineOverview>, WorkflowError>> + Send {
        let _ = (viewer, request);
        async {
            Err(WorkflowError::Invalid(
                "This CRM does not take imports.".into(),
            ))
        }
    }

    /// What an import `request` made of an entry of `pipeline`, when it made
    /// one: its row, or unavailable once deleted; `None` when it made none.
    fn imported_entry(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        request: ImportRequest,
    ) -> impl Future<Output = Result<Option<ImportedEntry>, WorkflowError>> + Send {
        let _ = (viewer, pipeline, request);
        async {
            Err(WorkflowError::Invalid(
                "This CRM does not take imports.".into(),
            ))
        }
    }

    /// Whether a pipeline an import recorded in `team`, or its entry `row`,
    /// is still there for the viewer: the pipeline live, untrashed, visible
    /// and in `team`, and the row still in it. A viewer whose team is no
    /// longer `team` gets [`CrmError::ImportTeamChanged`].
    fn imported_live(
        &self,
        viewer: &Viewer,
        team: Uuid,
        pipeline: Uuid,
        row: Option<Uuid>,
    ) -> impl Future<Output = Result<bool, WorkflowError>> + Send {
        let _ = (viewer, team, pipeline, row);
        async {
            Err(WorkflowError::Invalid(
                "This CRM does not take imports.".into(),
            ))
        }
    }

    /// Add one entry for another CRM's import `request`, or return the row an
    /// earlier call for it added, or unavailable once that row was deleted.
    /// Distinct requests add distinct entries, even for one record.
    fn import_entry(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        addition: EntryAddition,
        request: ImportRequest,
    ) -> impl Future<Output = Result<ImportedEntry, WorkflowError>> + Send {
        let _ = (viewer, pipeline, addition, request);
        async {
            Err(WorkflowError::Invalid(
                "This CRM does not take imports.".into(),
            ))
        }
    }

    /// Rename, share, change fields, or sort a saved view of a pipeline.
    fn edit(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        edit: PipelineEdit,
    ) -> impl Future<Output = Result<PipelineOverview, WorkflowError>> + Send;
}

/// [`PipelineWorkflowService`] over the pipeline and CRM services.
pub struct PipelineWorkflowServiceImpl<Pipelines, Crm, Access> {
    pipelines: Arc<Pipelines>,
    crm: Arc<Crm>,
    access: Arc<Access>,
}

impl<Pipelines, Crm, Access> PipelineWorkflowServiceImpl<Pipelines, Crm, Access> {
    /// Compose the workflows from the services they run through.
    pub fn new(pipelines: Arc<Pipelines>, crm: Arc<Crm>, access: Arc<Access>) -> Self {
        Self {
            pipelines,
            crm,
            access,
        }
    }
}

impl<Pipelines, Crm, Access> PipelineWorkflowServiceImpl<Pipelines, Crm, Access>
where
    Pipelines: PipelineService,
    Crm: CrmService,
    Access: EntityAccessService,
{
    /// Add an import request's entry that no write made yet: authorized on
    /// the pipeline and on the record it tracks (its merge survivor, for a
    /// retired id) before the request is reserved.
    async fn fresh_entry(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        mut addition: EntryAddition,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> Result<ImportedEntry, WorkflowError> {
        let edit = self
            .import_receipt::<EditAccessLevel>(viewer, pipeline, request.team_id)
            .await?;
        let view = edit.try_into_requirement::<ViewAccessLevel>()?;
        let found = self.pipelines.get(view).await?.pipeline;
        if found.team_id != request.team_id {
            return Err(WorkflowError::Invalid(
                "The pipeline is not in the team the import was planned for.".into(),
            ));
        }
        // A pipeline grant does not grant the records it tracks. An import
        // names its record by id; an id merged away tracks its survivor.
        if let Some(record_type) = found.record_type {
            let Some(RecordTarget::Id(record)) = addition.record else {
                return Err(WorkflowError::Invalid(
                    "An imported entry names its record by id.".into(),
                ));
            };
            let current = self
                .current_records(&[record])
                .await?
                .pop()
                .unwrap_or(record);
            self.import_record_access(viewer, current, record_type, request.team_id)
                .await??;
            addition.record = Some(RecordTarget::Id(current));
        }
        let receipt = self.pipelines.reserve_import_entry(team, request).await?;
        if receipt.made {
            return self
                .made_entry(viewer, pipeline, &request, receipt.record_id)
                .await;
        }
        let added = match self
            .add_rows(
                viewer,
                pipeline,
                vec![addition],
                true,
                Some((request, receipt.record_id)),
            )
            .await
        {
            // Receipts go only with their team: one gone since its
            // reservation means the team was deleted meanwhile.
            Err(error)
                if !error.membership_refusal()
                    && self
                        .pipelines
                        .reread_import_entry(team, request)
                        .await?
                        .is_none() =>
            {
                return Err(WorkflowError::Crm(CrmError::ImportTeamChanged));
            }
            added => added?,
        };
        match added {
            Some(_) => Ok(ImportedEntry::Live {
                row: receipt.record_id,
                replayed: false,
            }),
            // Another write made it while this one waited for the lock.
            None => {
                self.made_entry(viewer, pipeline, &request, receipt.record_id)
                    .await
            }
        }
    }

    /// The viewer's current team, which must be the one `request` was
    /// planned for.
    async fn import_team(
        &self,
        viewer: &Viewer,
        request: &ImportRequest,
    ) -> Result<CrmTeamReceipt<MemberTeamRole>, WorkflowError> {
        // A viewer in no team any more left the request's team.
        let team = self
            .team(viewer)
            .await?
            .ok_or(CrmError::ImportTeamChanged)?;
        if team.team_id() != request.team_id {
            return Err(CrmError::ImportTeamChanged.into());
        }
        Ok(team)
    }

    /// An imported pipeline with its fields, as the viewer reads it.
    async fn imported_overview(
        &self,
        viewer: &Viewer,
        imported: ImportedPipeline,
    ) -> Result<ImportedPipelineOverview, WorkflowError> {
        let (id, replayed) = match imported {
            ImportedPipeline::Live { pipeline, replayed } => (pipeline.pipeline.id, replayed),
            ImportedPipeline::Unavailable => return Ok(ImportedPipelineOverview::Unavailable),
        };
        // A pipeline trashed, deleted or no longer visible since the receipt
        // was read is unavailable; a storage failure stays an error.
        let view = match self.receipt::<ViewAccessLevel>(viewer, id).await {
            Ok(view) => view,
            Err(WorkflowError::Access(
                AccessError::NotFound(_)
                | AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_),
            )) => return Ok(ImportedPipelineOverview::Unavailable),
            Err(error) => return Err(error),
        };
        let overview = match self.overview(&view).await {
            Ok(overview) => overview,
            Err(WorkflowError::Pipeline(PipelineError::NotFound)) => {
                return Ok(ImportedPipelineOverview::Unavailable);
            }
            Err(error) => return Err(error),
        };
        Ok(ImportedPipelineOverview::Live {
            overview: Box::new(overview),
            replayed,
        })
    }

    /// The entry row `row` a request made in `pipeline`: live, or
    /// unavailable once the row was deleted or its pipeline is gone (trashed,
    /// deleted or no longer visible). A pipeline of another team is refused.
    async fn made_entry(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        request: &ImportRequest,
        row: Uuid,
    ) -> Result<ImportedEntry, WorkflowError> {
        let Some(view) = self
            .live_import_pipeline(viewer, pipeline, request.team_id)
            .await?
        else {
            return Ok(ImportedEntry::Unavailable);
        };
        Ok(if self.row_still_in(view, row).await? {
            ImportedEntry::Live {
                row,
                replayed: true,
            }
        } else {
            ImportedEntry::Unavailable
        })
    }

    /// The viewer's receipt for an imported `pipeline` of `team` while it is
    /// live, untrashed and visible; `None` once it is not. A pipeline of
    /// another team is refused.
    async fn live_import_pipeline(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        team: Uuid,
    ) -> Result<Option<EntityAccessReceipt<ViewAccessLevel>>, WorkflowError> {
        let view = match self.receipt::<ViewAccessLevel>(viewer, pipeline).await {
            Ok(view) => view,
            Err(WorkflowError::Access(
                AccessError::NotFound(_)
                | AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_),
            )) => return Ok(None),
            Err(error) => return Err(error),
        };
        let found = match self.pipelines.get(view.clone()).await {
            Ok(found) => found,
            Err(PipelineError::NotFound) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if found.pipeline.team_id != team {
            return Err(WorkflowError::Invalid(
                "The pipeline is not in the team the import was planned for.".into(),
            ));
        }
        if found.pipeline.trashed_at.is_some() {
            return Ok(None);
        }
        Ok(Some(view))
    }

    /// Whether entry `row` is still in the pipeline of `view`.
    async fn row_still_in(
        &self,
        view: EntityAccessReceipt<ViewAccessLevel>,
        row: Uuid,
    ) -> Result<bool, WorkflowError> {
        let id = RowId::from_uuid(row);
        // Trashed after the pipeline was read, its row read finds it gone.
        let rows = match self.pipelines.read_stored_rows(view, &[id]).await {
            Ok(rows) => rows,
            Err(PipelineError::NotFound) => return Ok(false),
            // Contended keeps its CRM classification for the import.
            Err(PipelineError::Crm(error)) => return Err(error.into()),
            Err(error) => return Err(error.into()),
        };
        Ok(rows.iter().any(|stored| stored.row_id == id))
    }

    /// [`PipelineWorkflowService::add`]. With an import request and its
    /// reserved row id, the one addition takes that id and commits with the
    /// request's receipt; `None` when another write made it first.
    async fn add_rows(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        additions: Vec<EntryAddition>,
        allow_duplicates: bool,
        import: Option<(ImportRequest, Uuid)>,
    ) -> Result<Option<AddedEntries>, WorkflowError> {
        if additions.is_empty() {
            return Err(WorkflowError::Invalid(
                "Name at least one entry to add.".into(),
            ));
        }
        let import_team = import.map(|(request, _)| request.team_id);
        let receipt = match import_team {
            Some(team) => {
                self.import_receipt::<EditAccessLevel>(viewer, pipeline, team)
                    .await?
            }
            None => self.receipt::<EditAccessLevel>(viewer, pipeline).await?,
        };
        let view = receipt.clone().try_into_requirement::<ViewAccessLevel>()?;
        let overview = self.overview(&view).await?;
        let team = self.team(viewer).await?;
        let (inserts, already) = match overview.pipeline.pipeline.record_type {
            Some(record_type) => {
                self.tracked_inserts(
                    viewer,
                    &view,
                    &overview,
                    record_type,
                    team.as_ref(),
                    import_team,
                    additions,
                    allow_duplicates,
                )
                .await?
            }
            None => (generic_inserts(&overview, &additions, viewer)?, Vec::new()),
        };

        let (added, version) = if inserts.is_empty() {
            (Vec::new(), None)
        } else {
            let ids = import.map(|(_, row)| vec![RowId::from_uuid(row)]);
            let op = DatabaseOp::Rows {
                table: overview.pipeline.pipeline.table_id,
                change: RowsChange::Insert { rows: inserts, ids },
            };
            let batch = OpBatch::from(vec![op]);
            let (results, version) = match import {
                None => self.apply(receipt, viewer, batch).await?,
                Some((request, row)) => {
                    // The import reports its reserved row, so nothing is read
                    // back: once committed, its team (and the pipeline) may
                    // already be deleted.
                    return Ok(self
                        .apply_import(receipt, viewer, batch, request, row)
                        .await?
                        .map(|(_, version)| AddedEntries {
                            added: Vec::new(),
                            already_present: Vec::new(),
                            version,
                        }));
                }
            };
            let added = results
                .into_iter()
                .flat_map(|result| match result {
                    OpResult::Rows {
                        change: RowsResult::Inserted { rows },
                        ..
                    } => rows,
                    _ => Vec::new(),
                })
                .collect();
            (added, version)
        };
        let rows = self
            .pipelines
            .read_rows(
                view.clone(),
                &[added.as_slice(), already.as_slice()].concat(),
            )
            .await?;
        let references: Vec<&StorageRow> = rows.iter().collect();
        let records = self.records(&view, &references).await?;
        let views = |ids: &[RowId]| -> Vec<PipelineEntryView> {
            ids.iter()
                .filter_map(|id| rows.iter().find(|row| row.row_id == *id))
                .map(|row| entry_view(&overview, row, &records))
                .collect()
        };
        Ok(Some(AddedEntries {
            added: views(&added),
            already_present: views(&already),
            version,
        }))
    }

    async fn receipt<T: RequiredPermission>(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
    ) -> Result<EntityAccessReceipt<T>, WorkflowError> {
        Ok(self
            .access
            .generate_entity_access_receipt::<T>(
                &viewer.user_id,
                None,
                &pipeline.to_string(),
                EntityType::CrmPipeline,
            )
            .await?)
    }

    /// An import's receipt on `pipeline`, refused first by the caller's
    /// membership read with the grant: one who left `request_team` or lost
    /// CRM access in it is refused as that, even beside a direct or channel
    /// grant that outlived the team.
    async fn import_receipt<T: RequiredPermission>(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        request_team: Uuid,
    ) -> Result<EntityAccessReceipt<T>, WorkflowError> {
        let found = self
            .access
            .generate_import_pipeline_receipt::<T>(&viewer.user_id, pipeline)
            .await?;
        Ok(import_access(found, request_team)??)
    }

    /// Whether an import's caller may see `record`, classified as
    /// [`Self::import_receipt`] classifies the pipeline: a membership
    /// refusal is the error, the record's own refusal the inner one.
    async fn import_record_access(
        &self,
        viewer: &Viewer,
        record: Uuid,
        record_type: PipelineRecordType,
        request_team: Uuid,
    ) -> Result<Result<(), AccessError>, WorkflowError> {
        let found = self
            .access
            .get_import_crm_entity_permission_with_team(
                &viewer.user_id,
                record,
                match record_type {
                    PipelineRecordType::Company => EntityType::CrmCompany,
                    PipelineRecordType::Contact => EntityType::CrmContact,
                },
            )
            .await?;
        Ok(
            import_access(found, request_team)?.and_then(|(permission, ..)| {
                if permission.satisfies::<ViewAccessLevel>() {
                    Ok(())
                } else {
                    Err(AccessError::Unauthorized)
                }
            }),
        )
    }

    /// The viewer's team CRM, `None` for a user in no team.
    async fn team(
        &self,
        viewer: &Viewer,
    ) -> Result<Option<CrmTeamReceipt<MemberTeamRole>>, WorkflowError> {
        let Some(team) = self.access.get_user_team(&viewer.user_id).await? else {
            return Ok(None);
        };
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            viewer.user_id.clone(),
            Entity {
                entity_id: team.team_id.to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role: team.role },
        )?;
        Ok(Some(CrmTeamReceipt::from_team_receipt(receipt)?))
    }

    async fn overview(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<PipelineOverview, WorkflowError> {
        let pipeline = self.pipelines.get(receipt.clone()).await?;
        let table = self.pipelines.table(receipt.clone()).await?;
        Ok(PipelineOverview::new(pipeline, table))
    }

    /// The records `rows` track, named as the viewer sees them through the
    /// pipeline the receipt is for, which holds the rows.
    async fn records(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        rows: &[&StorageRow],
    ) -> Result<HashMap<Uuid, PipelineRecord>, WorkflowError> {
        Ok(self
            .pipelines
            .row_records(receipt.clone(), rows)
            .await?
            .into_iter()
            .map(|record| (record.id, record))
            .collect())
    }

    /// The records the ids name now, in order: a merged company's or
    /// contact's old id names the record it was merged into. Grants nothing.
    async fn current_records(&self, records: &[Uuid]) -> Result<Vec<Uuid>, WorkflowError> {
        if records.is_empty() {
            return Ok(Vec::new());
        }
        let (companies, contacts) = futures::try_join!(
            self.access.merged_crm_company_ids(records),
            self.access.merged_crm_contact_ids(records),
        )?;
        Ok(records
            .iter()
            .map(|id| {
                companies
                    .get(id)
                    .or_else(|| contacts.get(id))
                    .copied()
                    .unwrap_or(*id)
            })
            .collect())
    }

    /// The entries `targets` name: an entry must be this pipeline's, a
    /// record must have one entry when `one_per_record`.
    async fn target_rows(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        overview: &PipelineOverview,
        targets: &[EntryTarget],
        one_per_record: bool,
    ) -> Result<Vec<Vec<RowId>>, WorkflowError> {
        let name = &overview.pipeline.pipeline.name;
        let requested: Vec<Uuid> = targets
            .iter()
            .filter_map(|target| match target {
                EntryTarget::Record(id) => Some(*id),
                EntryTarget::Entry(_) => None,
            })
            .collect();
        let records = self.current_records(&requested).await?;
        let current: HashMap<Uuid, Uuid> =
            requested.into_iter().zip(records.iter().copied()).collect();
        let mut by_record: HashMap<Uuid, Vec<RowId>> = HashMap::new();
        for reference in self
            .pipelines
            .record_rows(receipt.clone(), &records)
            .await?
        {
            by_record
                .entry(reference.record_id)
                .or_default()
                .push(reference.row_id);
        }
        let entries: Vec<RowId> = targets
            .iter()
            .filter_map(|target| match target {
                EntryTarget::Entry(id) => Some(*id),
                EntryTarget::Record(_) => None,
            })
            .collect();
        let existing: HashSet<RowId> = if entries.is_empty() {
            HashSet::new()
        } else {
            // Only row existence is checked here; avoid activity lookups before writes.
            self.pipelines
                .read_stored_rows(receipt.clone(), &entries)
                .await?
                .into_iter()
                .map(|row| row.row_id)
                .collect()
        };
        targets
            .iter()
            .map(|target| match target {
                EntryTarget::Entry(id) if existing.contains(id) => Ok(vec![*id]),
                EntryTarget::Entry(id) => Err(WorkflowError::Invalid(format!(
                    "Pipeline \"{name}\" has no entry {id}. Find entry ids with FindPipelineEntries."
                ))),
                EntryTarget::Record(id) => match by_record.get(&current[id]).cloned() {
                    None => Err(WorkflowError::Invalid(format!(
                        "Record {id} has no entry in pipeline \"{name}\". Add it with AddToPipeline."
                    ))),
                    Some(rows) if one_per_record && rows.len() > 1 => {
                        let ids: Vec<String> = rows.iter().map(ToString::to_string).collect();
                        Err(WorkflowError::Invalid(format!(
                            "Record {id} has {} entries in pipeline \"{name}\" ({}). Name the \
                             one to change by its entryId.",
                            rows.len(),
                            ids.join(", ")
                        )))
                    }
                    Some(rows) => Ok(rows),
                },
            })
            .collect()
    }

    /// The rows `additions` insert into a tracked pipeline, and the entries of
    /// records already in it that are not added again.
    #[expect(
        clippy::too_many_arguments,
        reason = "one private step of `add`, sharing what it has already read"
    )]
    async fn tracked_inserts(
        &self,
        viewer: &Viewer,
        view: &EntityAccessReceipt<ViewAccessLevel>,
        overview: &PipelineOverview,
        record_type: PipelineRecordType,
        team: Option<&CrmTeamReceipt<MemberTeamRole>>,
        import_team: Option<Uuid>,
        additions: Vec<EntryAddition>,
        allow_duplicates: bool,
    ) -> Result<(Vec<Vec<CellWrite>>, Vec<RowId>), WorkflowError> {
        let record_field = overview
            .record_field()
            .ok_or_else(|| {
                WorkflowError::Invalid(format!(
                    "Pipeline \"{}\" has lost its record field.",
                    overview.pipeline.pipeline.name
                ))
            })?
            .id;
        let requested: Vec<Uuid> = additions
            .iter()
            .filter_map(|addition| match addition.record {
                Some(RecordTarget::Id(id)) => Some(id),
                Some(RecordTarget::Email(_)) | None => None,
            })
            .collect();
        let current: HashMap<Uuid, Uuid> = requested
            .iter()
            .copied()
            .zip(self.current_records(&requested).await?)
            .collect();
        let mut resolved = Vec::with_capacity(additions.len());
        for addition in additions {
            let id = match &addition.record {
                None => {
                    return Err(WorkflowError::Invalid(
                        "Give each entry exactly one of recordId or email.".into(),
                    ));
                }
                Some(RecordTarget::Id(id)) => current[id],
                Some(RecordTarget::Email(email)) => {
                    let team = team.ok_or(WorkflowError::NoTeam)?;
                    let contact = self
                        .crm
                        .get_contact_by_email(team, email)
                        .await?
                        .ok_or_else(|| {
                            WorkflowError::Invalid(format!(
                                "No contact in the team's CRM has the email {email}."
                            ))
                        })?;
                    match record_type {
                        PipelineRecordType::Company => contact.company_id.ok_or_else(|| {
                            WorkflowError::Invalid(format!(
                                "The contact with the email {email} has no company."
                            ))
                        })?,
                        PipelineRecordType::Contact => contact.id,
                    }
                }
            };
            // An import's check is classified by the caller's membership read
            // with the record; only the record's own refusal is reworded.
            let checked = match import_team {
                Some(import_team) => {
                    self.import_record_access(viewer, id, record_type, import_team)
                        .await?
                }
                None => self
                    .access
                    .generate_entity_access_receipt::<ViewAccessLevel>(
                        &viewer.user_id,
                        None,
                        &id.to_string(),
                        match record_type {
                            PipelineRecordType::Company => EntityType::CrmCompany,
                            PipelineRecordType::Contact => EntityType::CrmContact,
                        },
                    )
                    .await
                    .map(drop),
            };
            checked.map_err(|error| match error {
                AccessError::NotFound(_)
                | AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_)
                | AccessError::BadRequest(_) => WorkflowError::Invalid(match record_type {
                    PipelineRecordType::Company => format!(
                        "{id} is not a CRM company the user can see. Find company ids with \
                             ListCompanies, or add a company by one of its contacts' email."
                    ),
                    PipelineRecordType::Contact => format!(
                        "{id} is not a CRM contact the user can see. Add a contact by its \
                             email address."
                    ),
                }),
                other => other.into(),
            })?;
            let cells = cells(overview, &addition.set, viewer)?;
            resolved.push((id, cells));
        }

        let ids: Vec<Uuid> = resolved.iter().map(|(id, _)| *id).collect();
        let mut present: HashMap<Uuid, RowId> = HashMap::new();
        for reference in self.pipelines.record_rows(view.clone(), &ids).await? {
            present
                .entry(reference.record_id)
                .or_insert(reference.row_id);
        }
        let mut seen = HashSet::new();
        let mut already = Vec::new();
        let mut inserts = Vec::new();
        for (id, mut cells) in resolved {
            if !allow_duplicates {
                if !seen.insert(id) {
                    continue;
                }
                if let Some(row) = present.get(&id) {
                    already.push(*row);
                    continue;
                }
            }
            cells.insert(
                0,
                CellWrite {
                    column: record_field,
                    value: CellValue::Entities(vec![EntityRef {
                        entity_type: record_type.entity_kind(),
                        entity_id: id.to_string(),
                    }]),
                },
            );
            inserts.push(cells);
        }
        Ok((inserts, already))
    }

    /// [`Self::apply`] for an import request's entry; `None` when another
    /// write made it first.
    async fn apply_import(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: &Viewer,
        batch: OpBatch,
        request: ImportRequest,
        row: Uuid,
    ) -> Result<Option<(Vec<OpResult>, Option<TableVersion>)>, WorkflowError> {
        let written = self
            .pipelines
            .apply_import_entry(receipt, viewer.acting_bot, batch, request, row)
            .await
            .map_err(refused_rows)?;
        let applied = match written {
            ImportEntryWrite::Added(applied) => applied,
            ImportEntryWrite::Made(_) => return Ok(None),
        };
        let version = applied
            .results
            .iter()
            .filter_map(OpResult::table_version)
            .next_back();
        Ok(Some((applied.results, version)))
    }

    /// Apply `ops` as the viewer, with the table's version after the write.
    async fn apply(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: &Viewer,
        batch: OpBatch,
    ) -> Result<(Vec<OpResult>, Option<TableVersion>), WorkflowError> {
        let applied = self
            .pipelines
            .apply_ops(receipt, viewer.acting_bot, batch)
            .await
            .map_err(refused_rows)?;
        let version = applied
            .results
            .iter()
            .filter_map(OpResult::table_version)
            .next_back();
        Ok((applied.results, version))
    }
}

/// Record an import lookup's outcome on the current span, and for a failure
/// only its kind.
fn record_lookup(outcome: Result<&'static str, &WorkflowError>) {
    let span = tracing::Span::current();
    match outcome {
        Ok(outcome) => span.record("outcome", outcome),
        Err(error) => {
            tracing::error!(
                error.kind = error.import_error_kind(),
                "the import lookup failed"
            );
            span.record("outcome", "failed")
        }
    };
}

/// A refused row is a caller-correctable workflow error. CSV import retries
/// these individually and reports invalid rows while still accepting the
/// valid rows in the same batch.
fn refused_rows(error: PipelineError) -> WorkflowError {
    match error {
        PipelineError::Database(databases_core::models::DatabaseError::InvalidOp(refusal)) => {
            WorkflowError::Invalid(refusal.reason)
        }
        other => other.into(),
    }
}

/// The ops that give a new pipeline its requested stages and fields.
fn schema_ops(
    overview: &PipelineOverview,
    input: &NewPipeline,
) -> Result<Vec<DatabaseOp>, WorkflowError> {
    let mut ops = Vec::new();
    if !input.stages.is_empty() && input.record_type.is_none() {
        ops.push(add_field(
            overview,
            &NewField {
                name: STAGE_FIELD.to_owned(),
                kind: NewFieldKind::Select,
                options: input.stages.clone(),
            },
        )?);
    } else if !input.stages.is_empty() {
        let stage = overview.field(STAGE_FIELD)?;
        ops.extend(stage.options.iter().map(|(option, _)| DatabaseOp::Column {
            table: overview.pipeline.pipeline.table_id,
            column: stage.id,
            change: ColumnChange::DeleteOption { option: *option },
        }));
        ops.push(add_options(overview, stage, &input.stages));
    }
    for field in &input.fields {
        ops.push(add_field(overview, field)?);
    }
    Ok(ops)
}

/// The rows `additions` insert into a generic pipeline: free-form, so each
/// names only its fields and is always a new row.
fn generic_inserts(
    overview: &PipelineOverview,
    additions: &[EntryAddition],
    viewer: &Viewer,
) -> Result<Vec<Vec<CellWrite>>, WorkflowError> {
    let name = &overview.pipeline.pipeline.name;
    additions
        .iter()
        .map(|addition| {
            if addition.record.is_some() {
                return Err(WorkflowError::Invalid(format!(
                    "Pipeline \"{name}\" tracks no companies or contacts. Leave out recordId and \
                     email, and fill in its fields with `set`."
                )));
            }
            cells(overview, &addition.set, viewer)
        })
        .collect()
}

impl<Pipelines, Crm, Access> PipelineWorkflowService
    for PipelineWorkflowServiceImpl<Pipelines, Crm, Access>
where
    Pipelines: PipelineService,
    Crm: CrmService,
    Access: EntityAccessService,
{
    #[tracing::instrument(skip_all, err)]
    async fn pipelines(&self, viewer: &Viewer) -> Result<Vec<PipelineOverview>, WorkflowError> {
        let team = self.team(viewer).await?.ok_or(WorkflowError::NoTeam)?;
        let mut overviews = Vec::new();
        for pipeline in self.pipelines.list(team).await? {
            let receipt = self
                .receipt::<ViewAccessLevel>(viewer, pipeline.pipeline.id)
                .await?;
            let table = self.pipelines.table(receipt).await?;
            overviews.push(PipelineOverview::new(pipeline, table));
        }
        Ok(overviews)
    }

    #[tracing::instrument(skip_all, fields(pipeline = %pipeline), err)]
    async fn find(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        query: EntryQuery,
    ) -> Result<FoundEntries, WorkflowError> {
        let receipt = self.receipt::<ViewAccessLevel>(viewer, pipeline).await?;
        let overview = self.overview(&receipt).await?;
        let filters = query
            .filters
            .iter()
            .map(|(name, wanted)| {
                let field = overview.field(name)?;
                // A wrong label or person fails here, even when no entry exists.
                fields::matches(field, None, wanted, &viewer.user_id)
                    .map_err(WorkflowError::Invalid)?;
                Ok((field, wanted))
            })
            .collect::<Result<Vec<_>, WorkflowError>>()?;
        let sort = query
            .sort
            .as_ref()
            .map(|(name, descending)| Ok::<_, WorkflowError>((overview.field(name)?, *descending)))
            .transpose()?;

        let (rows, complete) = self.scan(&receipt).await?;
        let record_field = overview.record_field().map(|field| field.id);
        let wanted_records: HashSet<Uuid> = self
            .current_records(&query.records)
            .await?
            .into_iter()
            .collect();
        let mut matched = Vec::new();
        for row in &rows {
            let tracked = record_field.and_then(|id| record_id(row.cells.get(&id)));
            if !wanted_records.is_empty() && !tracked.is_some_and(|id| wanted_records.contains(&id))
            {
                continue;
            }
            let mut keep = true;
            for (field, wanted) in &filters {
                if !fields::matches(field, row.cells.get(&field.id), wanted, &viewer.user_id)
                    .map_err(WorkflowError::Invalid)?
                {
                    keep = false;
                    break;
                }
            }
            if keep {
                matched.push(row);
            }
        }

        let records = self.records(&receipt, &matched).await?;
        let mut entries: Vec<PipelineEntryView> = matched
            .into_iter()
            .map(|row| entry_view(&overview, row, &records))
            .filter(|entry| {
                query
                    .search
                    .as_deref()
                    .is_none_or(|search| matches_search(entry, search))
            })
            .collect();
        let counts = option_counts(&overview, &entries);
        let totals = totals(&overview, &entries);
        if let Some((field, descending)) = sort {
            if field.is_record() {
                let distinct: Vec<Uuid> = entries
                    .iter()
                    .filter_map(|entry| {
                        entry
                            .record
                            .as_ref()
                            .filter(|record| record.name.is_some())
                            .map(|record| record.id)
                    })
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                let ranks = if distinct.len() <= 1 {
                    HashMap::new()
                } else {
                    self.pipelines
                        .record_sort_ranks(receipt.clone(), &distinct)
                        .await?
                };
                entries.sort_by(|left, right| {
                    let rank_of = |entry: &PipelineEntryView| {
                        let record = entry.record.as_ref().filter(|r| r.name.is_some())?;
                        if distinct.len() <= 1 {
                            Some(1)
                        } else {
                            ranks.get(&record.id).copied()
                        }
                    };
                    match (rank_of(left), rank_of(right)) {
                        (Some(l), Some(r)) => {
                            if descending {
                                r.cmp(&l)
                            } else {
                                l.cmp(&r)
                            }
                        }
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => std::cmp::Ordering::Equal,
                    }
                });
            } else {
                entries.sort_by(|left, right| {
                    fields::compare(
                        field,
                        value_of(left, &field.name),
                        value_of(right, &field.name),
                        descending,
                    )
                });
            }
        }
        let matched = entries.len();
        entries.truncate(query.limit);
        Ok(FoundEntries {
            pipeline: overview,
            entries,
            matched,
            complete,
            counts,
            totals,
        })
    }

    #[tracing::instrument(skip_all, err)]
    async fn search_entries(
        &self,
        viewer: &Viewer,
        search: &str,
        limit: usize,
    ) -> Result<Vec<RecordEntries>, WorkflowError> {
        let mut found = Vec::new();
        for overview in self.pipelines(viewer).await? {
            let query = EntryQuery {
                search: Some(search.to_owned()),
                limit,
                ..Default::default()
            };
            let matches = self
                .find(viewer, overview.pipeline.pipeline.id, query)
                .await?;
            if !matches.entries.is_empty() {
                found.push(RecordEntries {
                    pipeline: matches.pipeline.pipeline,
                    entries: matches.entries,
                });
            }
        }
        Ok(found)
    }

    #[tracing::instrument(skip_all, err)]
    async fn record_entries(
        &self,
        viewer: &Viewer,
        records: &[Uuid],
    ) -> Result<Vec<RecordEntries>, WorkflowError> {
        let records = self.current_records(records).await?;
        let mut found: Vec<RecordEntries> = Vec::new();
        for record_type in [PipelineRecordType::Company, PipelineRecordType::Contact] {
            let entries = self
                .pipelines
                .entries(&viewer.user_id, record_type, &records)
                .await?;
            let named: HashMap<Uuid, PipelineRecord> = self
                .pipelines
                .entry_records(&viewer.user_id, record_type, &entries)
                .await?
                .into_iter()
                .map(|record| (record.id, record))
                .collect();
            for entry in entries {
                let pipeline = entry.pipeline.pipeline.clone();
                let fields: Vec<PipelineField> = entry
                    .columns
                    .iter()
                    .map(|column| PipelineField::new(column, &pipeline))
                    .collect();
                let view = PipelineEntryView {
                    entry_id: entry.row_id,
                    record: Some(
                        named
                            .get(&entry.record_id)
                            .cloned()
                            .unwrap_or_else(|| PipelineRecord::unnamed(entry.record_id)),
                    ),
                    fields: field_values(&fields, &entry.cells),
                    currencies: currencies(&pipeline, &fields, &entry.cells),
                };
                match found
                    .iter_mut()
                    .find(|group| group.pipeline.pipeline.id == pipeline.id)
                {
                    Some(group) => group.entries.push(view),
                    None => found.push(RecordEntries {
                        pipeline: entry.pipeline.as_ref().clone(),
                        entries: vec![view],
                    }),
                }
            }
        }
        Ok(found)
    }

    #[tracing::instrument(skip_all, fields(pipeline = %pipeline), err)]
    async fn add(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        additions: Vec<EntryAddition>,
        allow_duplicates: bool,
    ) -> Result<AddedEntries, WorkflowError> {
        self.add_rows(viewer, pipeline, additions, allow_duplicates, None)
            .await?
            .ok_or_else(|| WorkflowError::Invalid("No entry was added.".into()))
    }

    #[tracing::instrument(name = "crm.import.pipeline_lookup", skip_all, fields(request_id = %request.id, outcome = tracing::field::Empty))]
    async fn imported_pipeline(
        &self,
        viewer: &Viewer,
        request: ImportRequest,
    ) -> Result<Option<ImportedPipelineOverview>, WorkflowError> {
        let found = async {
            let team = self.import_team(viewer, &request).await?;
            match self.pipelines.imported_pipeline(&team, request).await? {
                Some(imported) => self.imported_overview(viewer, imported).await.map(Some),
                None => Ok(None),
            }
        }
        .await;
        record_lookup(found.as_ref().map(|found| match found {
            None => "fresh",
            Some(ImportedPipelineOverview::Live { .. }) => "replayed",
            Some(ImportedPipelineOverview::Unavailable) => "unavailable",
        }));
        found
    }

    #[tracing::instrument(name = "crm.import.pipeline_workflow", skip_all, fields(request_id = %request.id))]
    async fn import_pipeline(
        &self,
        viewer: &Viewer,
        input: NewPipeline,
        request: ImportRequest,
    ) -> Result<ImportedPipelineOverview, WorkflowError> {
        let team = self.import_team(viewer, &request).await?;
        // What the request made comes before any check of this call's input.
        if let Some(imported) = self.pipelines.imported_pipeline(&team, request).await? {
            return self.imported_overview(viewer, imported).await;
        }
        let fields = input
            .fields
            .iter()
            .map(provisioned_field)
            .collect::<Result<Vec<_>, _>>()?;
        let imported = self
            .pipelines
            .import_pipeline(
                &team,
                CreatePipeline {
                    name: input.name.clone(),
                    record_type: input.record_type,
                    sharing: input.sharing,
                },
                request,
                input.stages,
                fields,
            )
            .await?;
        match self.imported_overview(viewer, imported).await? {
            // This call made it, so its receipt says why it is gone: still
            // there for a pipeline removed since, gone with a deleted team.
            // No second membership check: this call's one classification
            // stands.
            ImportedPipelineOverview::Unavailable => {
                match self
                    .pipelines
                    .reread_import_pipeline(&team, request)
                    .await?
                {
                    Some(_) => Ok(ImportedPipelineOverview::Unavailable),
                    None => Err(WorkflowError::Crm(CrmError::ImportTeamChanged)),
                }
            }
            live => Ok(live),
        }
    }

    #[tracing::instrument(name = "crm.import.entry_lookup", skip_all, fields(%pipeline, request_id = %request.id, outcome = tracing::field::Empty))]
    async fn imported_entry(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        request: ImportRequest,
    ) -> Result<Option<ImportedEntry>, WorkflowError> {
        let found = async {
            let team = self.import_team(viewer, &request).await?;
            let Some(receipt) = self
                .pipelines
                .read_import_entry(&team, request)
                .await?
                .filter(|receipt| receipt.made)
            else {
                return Ok(None);
            };
            self.made_entry(viewer, pipeline, &request, receipt.record_id)
                .await
                .map(Some)
        }
        .await;
        record_lookup(found.as_ref().map(|found| match found {
            None => "fresh",
            Some(ImportedEntry::Live { .. }) => "replayed",
            Some(ImportedEntry::Unavailable) => "unavailable",
        }));
        found
    }

    #[tracing::instrument(name = "crm.import.resolve_pipeline", skip_all, fields(%team, %pipeline, entry = row.is_some(), live = tracing::field::Empty))]
    async fn imported_live(
        &self,
        viewer: &Viewer,
        team: Uuid,
        pipeline: Uuid,
        row: Option<Uuid>,
    ) -> Result<bool, WorkflowError> {
        // A viewer in no team any more, or in another, left `team`.
        let current = self.team(viewer).await?;
        if current.is_none_or(|current| current.team_id() != team) {
            return Err(CrmError::ImportTeamChanged.into());
        }
        let live = match self.live_import_pipeline(viewer, pipeline, team).await? {
            None => false,
            Some(view) => match row {
                None => true,
                Some(row) => self.row_still_in(view, row).await?,
            },
        };
        tracing::Span::current().record("live", live);
        Ok(live)
    }

    #[tracing::instrument(name = "crm.import.entry", skip_all, fields(%pipeline, request_id = %request.id, outcome = tracing::field::Empty))]
    async fn import_entry(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        addition: EntryAddition,
        request: ImportRequest,
    ) -> Result<ImportedEntry, WorkflowError> {
        let imported = async {
            let team = self.import_team(viewer, &request).await?;
            if let Some(receipt) = self
                .pipelines
                .read_import_entry(&team, request)
                .await?
                .filter(|receipt| receipt.made)
            {
                return self
                    .made_entry(viewer, pipeline, &request, receipt.record_id)
                    .await;
            }
            match self
                .fresh_entry(viewer, pipeline, addition, &team, request)
                .await
            {
                Ok(entry) => Ok(entry),
                // A refusal of this create (a record no longer visible, a
                // stage rule added) does not stand when another write made
                // the entry meanwhile: that is replayed instead.
                // A membership refusal was classified, from one read, by the
                // check that made it, and stands.
                Err(error) if !error.membership_refusal() => {
                    // No second membership check: the refusal keeps this
                    // call's one classification.
                    match self
                        .pipelines
                        .reread_import_entry(&team, request)
                        .await?
                        .filter(|receipt| receipt.made)
                    {
                        Some(receipt) => {
                            self.made_entry(viewer, pipeline, &request, receipt.record_id)
                                .await
                        }
                        None => Err(error),
                    }
                }
                Err(error) => Err(error),
            }
        }
        .await;
        let span = tracing::Span::current();
        match &imported {
            Ok(ImportedEntry::Live {
                replayed: false, ..
            }) => span.record("outcome", "created"),
            Ok(ImportedEntry::Live { .. }) => span.record("outcome", "replayed"),
            Ok(ImportedEntry::Unavailable) => span.record("outcome", "unavailable"),
            Err(error) => {
                tracing::error!(
                    error.kind = error.import_error_kind(),
                    "the entry import failed"
                );
                span.record("outcome", "failed")
            }
        };
        imported
    }
    #[tracing::instrument(skip_all, fields(pipeline = %pipeline), err)]
    async fn update(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        updates: Vec<EntryUpdate>,
        base_version: Option<TableVersion>,
    ) -> Result<UpdatedEntries, WorkflowError> {
        if updates.is_empty() {
            return Err(WorkflowError::Invalid(
                "Name at least one entry to update.".into(),
            ));
        }
        let receipt = self.receipt::<EditAccessLevel>(viewer, pipeline).await?;
        let view = receipt.clone().try_into_requirement::<ViewAccessLevel>()?;
        let overview = self.overview(&view).await?;
        let targets: Vec<EntryTarget> = updates.iter().map(|update| update.target).collect();
        let rows: Vec<RowId> = self
            .target_rows(&view, &overview, &targets, true)
            .await?
            .into_iter()
            .flatten()
            .collect();
        let mut changes = Vec::with_capacity(updates.len());
        let mut seen = HashSet::new();
        for (row, update) in rows.iter().zip(&updates) {
            if update.set.is_empty() {
                return Err(WorkflowError::Invalid(format!(
                    "Name at least one field to set on entry {row}."
                )));
            }
            if !seen.insert(*row) {
                return Err(WorkflowError::Invalid(format!(
                    "Entry {row} is named twice; give all of its changes in one update."
                )));
            }
            changes.push(RowChange {
                row: *row,
                cells: cells(&overview, &update.set, viewer)?,
            });
        }

        // Only writable fields are compared; reading stored cells keeps activity
        // lookup failures out of edits, and pre-write contention stays retryable.
        let before = self.pipelines.read_stored_rows(view.clone(), &rows).await?;
        let table = overview.pipeline.pipeline.table_id;
        let batch = OpBatch {
            ops: vec![DatabaseOp::Rows {
                table,
                change: RowsChange::Update {
                    changes: RowChanges::PerRow { rows: changes },
                },
            }],
            base_versions: base_version
                .map(|version| HashMap::from([(table, version)]))
                .unwrap_or_default(),
        };
        let (_, version) = self.apply(receipt, viewer, batch).await?;
        // Only writable fields are reported here; a failed activity projection must
        // not turn an already committed edit into a failed response. Contention on
        // this post-commit readback must not tell callers to retry the committed edit.
        let after = self
            .pipelines
            .read_stored_rows(view.clone(), &rows)
            .await
            .map_err(|error| match error {
                PipelineError::Crm(CrmError::Contended) => PipelineError::Storage(
                    rootcause::report!("pipeline readback contended after committed update"),
                ),
                other => other,
            })?;
        let references: Vec<&StorageRow> = after.iter().collect();
        let records = self.records(&view, &references).await?;
        let updated = rows
            .iter()
            .zip(&updates)
            .map(|(row, update)| {
                let cells_of = |rows: &[StorageRow]| {
                    rows.iter()
                        .find(|candidate| candidate.row_id == *row)
                        .map(|found| found.cells.clone())
                        .unwrap_or_default()
                };
                let (old, new) = (cells_of(&before), cells_of(&after));
                let old_currencies =
                    currencies(&overview.pipeline.pipeline, &overview.fields, &old);
                let new_currencies =
                    currencies(&overview.pipeline.pipeline, &overview.fields, &new);
                let record = overview.record_field().map(|field| {
                    record_id(new.get(&field.id))
                        .map(|id| {
                            records
                                .get(&id)
                                .cloned()
                                .unwrap_or_else(|| PipelineRecord::unnamed(id))
                        })
                        .unwrap_or_else(|| PipelineRecord::unnamed(Uuid::nil()))
                });
                let changes = update
                    .set
                    .iter()
                    .filter_map(|(name, _)| overview.field(name).ok())
                    .map(|field| FieldChange {
                        before_currency: old_currencies.get(&field.name).cloned(),
                        after_currency: new_currencies.get(&field.name).cloned(),
                        field: field.name.clone(),
                        before: old
                            .get(&field.id)
                            .and_then(|v| fields::field_value(field, v)),
                        after: new
                            .get(&field.id)
                            .and_then(|v| fields::field_value(field, v)),
                    })
                    .collect();
                UpdatedEntry {
                    entry_id: *row,
                    record,
                    changes,
                }
            })
            .collect();
        Ok(UpdatedEntries { updated, version })
    }

    #[tracing::instrument(skip_all, fields(pipeline = %pipeline), err)]
    async fn remove(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        targets: Vec<EntryTarget>,
    ) -> Result<RemovedEntries, WorkflowError> {
        if targets.is_empty() {
            return Err(WorkflowError::Invalid(
                "Name at least one entry to remove.".into(),
            ));
        }
        let receipt = self.receipt::<EditAccessLevel>(viewer, pipeline).await?;
        let view = receipt.clone().try_into_requirement::<ViewAccessLevel>()?;
        let overview = self.overview(&view).await?;
        let mut rows: Vec<RowId> = self
            .target_rows(&view, &overview, &targets, false)
            .await?
            .into_iter()
            .flatten()
            .collect();
        let mut seen = HashSet::new();
        rows.retain(|row| seen.insert(*row));
        let before = self.pipelines.read_rows(view.clone(), &rows).await?;
        let references: Vec<&StorageRow> = before.iter().collect();
        let records = self.records(&view, &references).await?;
        let op = DatabaseOp::Rows {
            table: overview.pipeline.pipeline.table_id,
            change: RowsChange::Delete { rows },
        };
        let (_, version) = self.apply(receipt, viewer, OpBatch::from(vec![op])).await?;
        Ok(RemovedEntries {
            removed: before
                .iter()
                .map(|row| entry_view(&overview, row, &records))
                .collect(),
            version,
        })
    }

    #[tracing::instrument(skip_all, err)]
    async fn create(
        &self,
        viewer: &Viewer,
        input: NewPipeline,
    ) -> Result<PipelineOverview, WorkflowError> {
        let team = self.team(viewer).await?.ok_or(WorkflowError::NoTeam)?;
        let created = self
            .pipelines
            .create(
                team,
                CreatePipeline {
                    name: input.name.clone(),
                    record_type: input.record_type,
                    sharing: input.sharing,
                },
            )
            .await?;
        let id = created.pipeline.id;
        let view = self.receipt::<ViewAccessLevel>(viewer, id).await?;
        let overview = self.overview(&view).await?;
        if input.stages.is_empty() && input.fields.is_empty() {
            return Ok(overview);
        }
        // The pipeline exists from here on, so a stage or field the caller sent
        // that cannot be set says so: retrying it would create a duplicate.
        let created = |error: WorkflowError| {
            WorkflowError::Invalid(format!(
                "Created pipeline \"{}\" ({id}) with the default stages and fields, but \
                 could not set its stages and fields: {error}. Edit the pipeline to change them.",
                overview.pipeline.pipeline.name
            ))
        };
        let ops = schema_ops(&overview, &input).map_err(created)?;
        let receipt = self.receipt::<EditAccessLevel>(viewer, id).await?;
        self.apply(receipt, viewer, OpBatch::from(ops))
            .await
            .map_err(created)?;
        self.overview(&view).await
    }

    #[tracing::instrument(skip_all, fields(pipeline = %pipeline), err)]
    async fn edit(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        edit: PipelineEdit,
    ) -> Result<PipelineOverview, WorkflowError> {
        let receipt = self.receipt::<EditAccessLevel>(viewer, pipeline).await?;
        let view = receipt.clone().try_into_requirement::<ViewAccessLevel>()?;
        let overview = self.overview(&view).await?;
        let table = overview.pipeline.pipeline.table_id;
        let removed_fields = edit
            .remove_fields
            .iter()
            .map(|name| overview.field(name).map(|field| field.id))
            .collect::<Result<HashSet<_>, _>>()?;
        let mut ops = Vec::new();
        // Apply the copied query before schema edits clean deleted field and
        // option references, so this update cannot restore those references.
        if let Some(sort) = &edit.view_sort {
            ops.push(ops::sort_view(&overview, sort, &removed_fields)?);
        }
        for (from, to) in &edit.rename_fields {
            let field = overview.field(from)?;
            ops.push(DatabaseOp::Column {
                table,
                column: field.id,
                change: ColumnChange::Rename {
                    name: to.trim().to_owned(),
                    previous_name: Some(field.name.clone()),
                },
            });
        }
        for name in &edit.remove_fields {
            let field = overview.field(name)?;
            if field.is_record() {
                return Err(WorkflowError::Invalid(format!(
                    "\"{}\" is the record each entry tracks and cannot be removed.",
                    field.name
                )));
            }
            ops.push(DatabaseOp::Column {
                table,
                column: field.id,
                change: ColumnChange::Delete,
            });
        }
        for field in &edit.add_fields {
            ops.push(add_field(&overview, field)?);
        }
        for (name, labels) in &edit.add_options {
            let field = select_field(&overview, name)?;
            ops.push(add_options(&overview, field, labels));
        }
        for (name, from, to) in &edit.rename_options {
            let field = select_field(&overview, name)?;
            ops.push(DatabaseOp::Column {
                table,
                column: field.id,
                change: ColumnChange::UpdateOption {
                    option: field.option(from).map_err(WorkflowError::Invalid)?,
                    label: Some(to.trim().to_owned()),
                    color: None,
                },
            });
        }
        for (name, label) in &edit.remove_options {
            let field = select_field(&overview, name)?;
            ops.push(DatabaseOp::Column {
                table,
                column: field.id,
                change: ColumnChange::DeleteOption {
                    option: field.option(label).map_err(WorkflowError::Invalid)?,
                },
            });
        }
        if ops.is_empty() && edit.name.is_none() && edit.sharing.is_none() {
            return Err(WorkflowError::Invalid(
                "Nothing to change: give a new name, sharing, field changes, or a saved-view sort."
                    .into(),
            ));
        }
        // Refuse a sharing change before writing anything else, so a refusal
        // never leaves the rest of the edit half-applied.
        let share = match edit.sharing {
            Some(sharing) => Some((
                self.receipt::<OwnerAccessLevel>(viewer, pipeline)
                    .await
                    .map_err(|_| {
                        WorkflowError::Invalid(
                            "Only the pipeline's owner can change who it is shared with; \
                             nothing was changed."
                                .into(),
                        )
                    })?,
                sharing,
            )),
            None => None,
        };
        if !ops.is_empty() {
            let mut batch = OpBatch::from(ops);
            // A sort replaces the query we read. Refuse a concurrent change
            // rather than restoring an old filter over the other editor's work.
            if edit.view_sort.is_some() {
                batch.base_versions.insert(table, overview.version);
            }
            self.apply(receipt.clone(), viewer, batch).await?;
        }
        if let Some(name) = edit.name {
            self.pipelines.rename(receipt, name).await?;
        }
        if let Some((owner, sharing)) = share {
            self.pipelines.share(owner, sharing).await?;
        }
        self.overview(&view).await
    }
}

impl<Pipelines, Crm, Access> PipelineWorkflowServiceImpl<Pipelines, Crm, Access>
where
    Pipelines: PipelineService,
{
    /// Every row of the pipeline up to [`MAX_SCANNED_ROWS`], and whether
    /// that was all of them.
    async fn scan(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<(Vec<StorageRow>, bool), WorkflowError> {
        let mut rows = Vec::new();
        let mut after = None;
        loop {
            let page = self
                .pipelines
                .query_rows(
                    receipt.clone(),
                    StorageRowsQuery {
                        after,
                        ..Default::default()
                    },
                )
                .await?;
            rows.extend(page.rows);
            match page.next {
                None => return Ok((rows, true)),
                Some(_) if rows.len() >= MAX_SCANNED_ROWS => {
                    rows.truncate(MAX_SCANNED_ROWS);
                    return Ok((rows, false));
                }
                Some(next) => after = Some(next),
            }
        }
    }
}
