//! Company activity is viewer-authorized data, never shared persisted row cells.

use super::*;
use databases_core::{
    models::{ColumnProtection, DatabaseError},
    storage::StorageRowProjection,
};
use databases_types::{ColumnChange, ColumnKind, DatabaseOp, NewColumn, RowChanges, RowsChange};
use macro_user_id::cowlike::CowLike;
use properties_types::{DataType, shared::date_value::DateValue};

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

pub(super) struct CompanyActivity<'a, R> {
    pub repo: &'a R,
    pub pipeline: &'a Pipeline,
    pub viewer: &'a str,
}

impl<R: PipelineRepo> StorageRowProjection for CompanyActivity<'_, R> {
    fn columns(&self) -> &[ColumnId] {
        self.pipeline.last_activity_column_id.as_slice()
    }
    #[tracing::instrument(name = "crm.pipeline.project_activity", skip_all, fields(pipeline_id = %self.pipeline.id, row_count = rows.len()))]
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
        let records: Vec<_> = records.into_iter().collect();
        let mut activity = HashMap::new();
        for batch in records.chunks(super::super::previews::MAX_PREVIEW_IDS) {
            activity.extend(
                self.repo
                    .company_activity(self.viewer, batch)
                    .await
                    .map_err(|error| {
                        DatabaseError::Repo(rootcause::Report::new(error).into_dynamic())
                    })?,
            );
        }
        for (row, reference) in rows.iter_mut().zip(referenced) {
            row.cells.remove(&column);
            if let Some(at) = reference.and_then(|id| activity.get(&id)) {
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
            .ok_or(PipelineError::NotFound)?;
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
        // Preserve any manually-created field and its values instead of repurposing it.
        let mut name = column.name;
        let mut suffix = 2;
        while table
            .columns
            .iter()
            .any(|existing| existing.name().eq_ignore_ascii_case(&name))
        {
            name = format!("Last Interaction ({suffix})");
            suffix += 1;
        }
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
