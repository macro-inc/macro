//! Company activity is viewer-authorized data, never shared persisted row cells.

use super::*;
use databases_core::{
    models::{ColumnProtection, DatabaseError},
    storage::StorageRowProjection,
};
use databases_types::{ColumnChange, ColumnKind, DatabaseOp, NewColumn, RowChanges, RowsChange};
use macro_user_id::cowlike::CowLike;
use properties_types::{DataType, shared::date_value::DateValue};
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};
use tokio::{sync::Mutex, time::Instant};
use tracing::Instrument;

/// A normal appended field whose values CRM supplies.
pub(super) fn column() -> ProvisionedColumn {
    ProvisionedColumn {
        id: ColumnId::generate(),
        name: "Last Interaction".into(),
        data_type: DataType::Date,
        entity_type: None,
        options: vec![],
        nullable: true,
        protections: vec![ColumnProtection::ChangeType],
    }
}

/// Keep a user's existing field names when adding the computed field.
pub(super) fn column_name<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<_> = names.into_iter().collect();
    let mut name = "Last Interaction".to_owned();
    let mut suffix = 2;
    while names
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(&name))
    {
        name = format!("Last Interaction ({suffix})");
        suffix += 1;
    }
    name
}

pub(super) fn decorate_columns(pipeline: &Pipeline, columns: &mut [ColumnDetail]) {
    for column in columns {
        if Some(column.column.id) == pipeline.last_activity_column_id {
            column.writable = false;
            if !column
                .column
                .protections
                .contains(&ColumnProtection::ChangeType)
            {
                column.column.protections.push(ColumnProtection::ChangeType);
            }
        }
    }
}

pub(super) fn validate_writes(
    column: Option<ColumnId>,
    batch: &OpBatch,
) -> Result<(), PipelineError> {
    let Some(column) = column else {
        return Ok(());
    };
    for op in &batch.ops {
        let cells: Vec<_> = match op {
            DatabaseOp::Rows {
                change: RowsChange::Insert { rows, .. },
                ..
            } => rows.iter().flatten().collect(),
            DatabaseOp::Rows {
                change:
                    RowsChange::Update {
                        changes: RowChanges::Uniform { cells, .. },
                    },
                ..
            } => cells.iter().collect(),
            DatabaseOp::Rows {
                change:
                    RowsChange::Update {
                        changes: RowChanges::PerRow { rows },
                    },
                ..
            } => rows.iter().flat_map(|row| &row.cells).collect(),
            DatabaseOp::Column {
                column: target,
                change,
                ..
            } if *target == column => {
                if !matches!(change, ColumnChange::Rename { .. } | ColumnChange::Delete) {
                    return Err(PipelineError::Invalid("Last Interaction is read-only"));
                }
                continue;
            }
            _ => continue,
        };
        if cells.iter().any(|cell| cell.column == column) {
            return Err(PipelineError::Invalid("Last Interaction is read-only"));
        }
    }
    Ok(())
}

/// One deadline and trace for all batches of a request, never renewed per page.
struct ProjectionBudget {
    start: Instant,
    deadline: Instant,
    span: tracing::Span,
    batches: AtomicU64,
    companies: AtomicU64,
    exceeded: AtomicBool,
}

impl ProjectionBudget {
    fn new(pipeline: Option<Uuid>, duration: Duration) -> Self {
        let start = Instant::now();
        Self {
            start,
            deadline: start + duration,
            span: tracing::info_span!("crm.pipeline.activity_projection", pipeline_id = ?pipeline,
                batches = tracing::field::Empty, companies_projected = tracing::field::Empty,
                elapsed_ms = tracing::field::Empty, budget_exceeded = tracing::field::Empty),
            batches: AtomicU64::new(0),
            companies: AtomicU64::new(0),
            exceeded: AtomicBool::new(false),
        }
    }

    fn check(&self) -> Result<(), DatabaseError> {
        if Instant::now() >= self.deadline {
            self.exceeded.store(true, Ordering::Relaxed);
            return Err(DatabaseError::Repo(rootcause::report!(
                "Pipeline activity query timed out"
            )));
        }
        Ok(())
    }

    async fn run<T>(
        &self,
        companies: usize,
        future: impl Future<Output = Result<T, DatabaseError>>,
    ) -> Result<T, DatabaseError> {
        self.check()?;
        self.batches.fetch_add(1, Ordering::Relaxed);
        let result =
            tokio::time::timeout_at(self.deadline, future.instrument(self.span.clone())).await;
        self.check()?;
        let value = result.map_err(|error| {
            self.exceeded.store(true, Ordering::Relaxed);
            DatabaseError::Repo(rootcause::Report::new(error).into_dynamic())
        })??;
        self.companies
            .fetch_add(companies as u64, Ordering::Relaxed);
        Ok(value)
    }
}

impl Drop for ProjectionBudget {
    fn drop(&mut self) {
        self.span
            .record("batches", self.batches.load(Ordering::Relaxed));
        self.span.record(
            "companies_projected",
            self.companies.load(Ordering::Relaxed),
        );
        self.span
            .record("elapsed_ms", self.start.elapsed().as_millis() as u64);
        self.span
            .record("budget_exceeded", self.exceeded.load(Ordering::Relaxed));
    }
}

/// Shared by every pipeline represented in one record's Pipelines card.
pub(super) struct CompanyActivityRequest<'a, R: PipelineRepo> {
    repo: &'a R,
    viewer: &'a str,
    budget: ProjectionBudget,
    guard: Option<Mutex<R::Guard>>,
    // Cache denied and missing records too; repeated deals never repeat lookups.
    values: Mutex<HashMap<Uuid, Option<DateTime<Utc>>>>,
}

impl<'a, R: PipelineRepo> CompanyActivityRequest<'a, R> {
    pub fn new(repo: &'a R, viewer: &'a str, pipeline: Option<Uuid>) -> Self {
        Self {
            repo,
            viewer,
            budget: ProjectionBudget::new(pipeline, Duration::from_secs(15)),
            guard: None,
            values: Mutex::new(HashMap::new()),
        }
    }

    fn with_guard(repo: &'a R, guard: R::Guard, viewer: &'a str, pipeline: Uuid) -> Self {
        Self {
            repo,
            viewer,
            budget: ProjectionBudget::new(Some(pipeline), Duration::from_secs(15)),
            guard: Some(Mutex::new(guard)),
            values: Mutex::new(HashMap::new()),
        }
    }
}

pub(super) struct CompanyActivity<'a, R: PipelineRepo> {
    request: Arc<CompanyActivityRequest<'a, R>>,
    pipeline: &'a Pipeline,
}

impl<'a, R: PipelineRepo> CompanyActivity<'a, R> {
    pub fn new(repo: &'a R, pipeline: &'a Pipeline, viewer: &'a str) -> Self {
        Self::for_pipeline(
            Arc::new(CompanyActivityRequest::new(repo, viewer, Some(pipeline.id))),
            pipeline,
        )
    }

    pub fn with_guard(
        repo: &'a R,
        guard: R::Guard,
        pipeline: &'a Pipeline,
        viewer: &'a str,
    ) -> Self {
        Self::for_pipeline(
            Arc::new(CompanyActivityRequest::with_guard(
                repo,
                guard,
                viewer,
                pipeline.id,
            )),
            pipeline,
        )
    }

    pub fn for_pipeline(
        request: Arc<CompanyActivityRequest<'a, R>>,
        pipeline: &'a Pipeline,
    ) -> Self {
        Self { request, pipeline }
    }
}

impl<R: PipelineRepo> StorageRowProjection for CompanyActivity<'_, R> {
    fn check_budget(&self) -> Result<(), DatabaseError> {
        self.request.budget.check()
    }
    fn columns(&self) -> &[ColumnId] {
        self.pipeline.last_activity_column_id.as_slice()
    }
    fn sort_columns(&self) -> &[ColumnId] {
        if self.pipeline.record_type.is_some() {
            std::slice::from_ref(&self.pipeline.primary_column_id)
        } else {
            &[]
        }
    }
    async fn sort_ranks(
        &self,
        sorted_columns: &[ColumnId],
        rows: &[StorageRow],
    ) -> Result<HashMap<(ColumnId, RowId), u64>, DatabaseError> {
        let Some(record_type) = self.pipeline.record_type else {
            return Ok(HashMap::new());
        };
        let column = self.pipeline.primary_column_id;
        if !sorted_columns.contains(&column) {
            return Ok(HashMap::new());
        }
        let expected_entity = match record_type {
            PipelineRecordType::Company => PropertyEntityType::Company,
            PipelineRecordType::Contact => PropertyEntityType::Contact,
        };
        let referenced: Vec<(RowId, Uuid)> = rows
            .iter()
            .filter_map(|row| match row.cells.get(&column) {
                Some(PropertyValue::EntityRef(refs)) => refs
                    .first()
                    .filter(|reference| reference.entity_type == expected_entity)
                    .and_then(|reference| reference.entity_id.parse::<Uuid>().ok())
                    .map(|id| (row.row_id, id)),
                _ => None,
            })
            .collect();
        if referenced.is_empty() {
            return Ok(HashMap::new());
        }
        let mut seen = std::collections::HashSet::with_capacity(referenced.len());
        let mut distinct = Vec::new();
        for &(_, id) in &referenced {
            if seen.insert(id) {
                distinct.push(id);
                if distinct.len() >= super::MAX_SORT_RANK_RECORDS {
                    break;
                }
            }
        }
        let by_record = self
            .request
            .budget
            .run(distinct.len(), async {
                let result = match &self.request.guard {
                    Some(guard) => {
                        let mut guard = guard.lock().await;
                        self.request
                            .repo
                            .record_sort_ranks_in(
                                &mut *guard,
                                record_type,
                                self.request.viewer,
                                &distinct,
                            )
                            .await
                    }
                    None => {
                        self.request
                            .repo
                            .record_sort_ranks(record_type, self.request.viewer, &distinct)
                            .await
                    }
                };
                result.map_err(|error| {
                    DatabaseError::Repo(rootcause::Report::new(error).into_dynamic())
                })
            })
            .await?;
        self.request.budget.check()?;
        Ok(referenced
            .into_iter()
            .filter_map(|(row_id, record_id)| {
                by_record
                    .get(&record_id)
                    .copied()
                    .map(|rank| ((column, row_id), rank))
            })
            .collect())
    }
    async fn project(
        &self,
        columns: &[ColumnId],
        rows: &mut [StorageRow],
    ) -> Result<(), DatabaseError> {
        let Some(column) = self
            .pipeline
            .last_activity_column_id
            .filter(|id| columns.contains(id))
        else {
            return Ok(());
        };
        let referenced: Vec<_> = rows
            .iter()
            .map(
                |row| match row.cells.get(&self.pipeline.primary_column_id) {
                    Some(PropertyValue::EntityRef(refs)) => refs
                        .first()
                        .filter(|reference| reference.entity_type == PropertyEntityType::Company)
                        .and_then(|reference| reference.entity_id.parse::<Uuid>().ok()),
                    _ => None,
                },
            )
            .collect();
        let records: std::collections::BTreeSet<_> = referenced.iter().flatten().copied().collect();
        self.request.budget.check()?;
        let pending: Vec<_> = {
            let cached = self.request.values.lock().await;
            records
                .into_iter()
                .filter(|id| !cached.contains_key(id))
                .collect()
        };
        for batch in pending.chunks(super::super::previews::MAX_PREVIEW_IDS) {
            let found = self
                .request
                .budget
                .run(batch.len(), async {
                    self.request
                        .repo
                        .company_activity(self.request.viewer, batch)
                        .await
                        .map_err(|error| {
                            DatabaseError::Repo(rootcause::Report::new(error).into_dynamic())
                        })
                })
                .await?;
            let mut cached = self.request.values.lock().await;
            for id in batch {
                cached.insert(*id, found.get(id).copied());
            }
        }
        self.request.budget.check()?;
        let activity = self.request.values.lock().await;
        for (row, reference) in rows.iter_mut().zip(referenced) {
            row.cells.remove(&column);
            if let Some(at) = reference
                .and_then(|id| activity.get(&id))
                .and_then(Option::as_ref)
            {
                row.cells
                    .insert(column, PropertyValue::Date(DateValue::with_time(*at)));
            }
        }
        Ok(())
    }
}

impl<R, D, A, S> PipelineServiceImpl<R, D, A, S>
where
    R: PipelineRepo,
    D: DatabaseStorageService,
{
    pub(super) async fn read_projected_rows(
        &self,
        pipeline: &Pipeline,
        viewer: &str,
        rows: &[RowId],
    ) -> Result<Vec<StorageRow>, PipelineError> {
        let mut table = self
            .databases
            .storage_tables_rows(&[databases_core::storage::StorageRowsRead {
                database: pipeline.database_id,
                table: pipeline.table_id,
                rows: rows.to_vec(),
            }])
            .await?
            .pop()
            .ok_or(PipelineError::NotFound)?;
        table
            .project(&CompanyActivity::new(&self.repo, pipeline, viewer))
            .await?;
        Ok(table.rows)
    }
}

impl<R, D, A, S> PipelineServiceImpl<R, D, A, S>
where
    R: PipelineRepo,
    D: DatabaseStorageTransactions<Transaction = R::Guard>,
{
    /// Upgrade once under the existing pipeline write lock. A failed upgrade never
    /// prevents reading the old schema; the next read can retry the whole transaction.
    pub(super) async fn with_activity_column(&self, pipeline: Pipeline) -> Pipeline {
        if pipeline.record_type != Some(PipelineRecordType::Company)
            || pipeline.last_activity_column_id.is_some()
            || pipeline.trashed_at.is_some()
        {
            return pipeline;
        }
        match self.add_activity_column(&pipeline).await {
            Ok(column) => Pipeline {
                last_activity_column_id: Some(column),
                ..pipeline
            },
            Err(error) => {
                tracing::warn!(pipeline_id = %pipeline.id, error_kind = error.import_error_kind(), "pipeline activity schema upgrade deferred");
                pipeline
            }
        }
    }

    #[tracing::instrument(name = "crm.pipeline.add_activity_column", skip_all, fields(pipeline_id = %pipeline.id, created = tracing::field::Empty))]
    async fn add_activity_column(&self, pipeline: &Pipeline) -> Result<ColumnId, PipelineError> {
        let mut guard = self
            .repo
            .lock_write(pipeline.id)
            .await
            .map_err(storage)?
            .into_guard()?;
        // Read again after taking the lock: another first reader may have upgraded it.
        let fresh = self
            .repo
            .get_many(&[pipeline.id])
            .await
            .map_err(storage)?
            .pop()
            .ok_or(PipelineError::NotFound)?;
        if let Some(column) = fresh.last_activity_column_id {
            return Ok(column);
        }
        let table = self
            .databases
            .storage_tables(pipeline.database_id)
            .await?
            .into_iter()
            .find(|table| table.table.id == pipeline.table_id)
            .ok_or(PipelineError::NotFound)?;
        let column = column();
        let name = column_name(table.columns.iter().map(|existing| existing.name()));
        let batch = OpBatch {
            base_versions: [(pipeline.table_id, table.table.version)].into(),
            ops: vec![DatabaseOp::Column {
                table: pipeline.table_id,
                column: column.id,
                change: ColumnChange::Create {
                    definition: NewColumn::New {
                        name,
                        kind: ColumnKind::Date,
                        options: vec![],
                        infer_type: false,
                    },
                    after: None,
                },
            }],
        };
        let viewer = Viewer {
            user_id: MacroUserIdStr::parse_from_str(&pipeline.user_id)
                .map_err(|_| PipelineError::Invalid("Invalid pipeline owner"))?
                .into_owned(),
            acting_bot: None,
        };
        self.databases
            .apply_storage_ops_in(&mut guard, pipeline.database_id, viewer, batch)
            .await?;
        self.repo
            .set_activity_column(&mut guard, pipeline.id, column.id)
            .await
            .map_err(storage)?;
        self.repo.commit_write(guard).await.map_err(storage)?;
        tracing::Span::current().record("created", true);
        Ok(column.id)
    }
}

#[cfg(test)]
mod test;
