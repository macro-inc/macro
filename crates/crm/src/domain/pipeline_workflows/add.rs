//! Shared entry creation with explicit import history suppression.

use super::*;
use futures::FutureExt;

impl<Pipelines, Crm, Access> PipelineWorkflowServiceImpl<Pipelines, Crm, Access>
where
    Pipelines: PipelineService,
    Crm: CrmService,
    Access: EntityAccessService,
{
    pub(super) async fn add_with_activity(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        additions: Vec<EntryAddition>,
        allow_duplicates: bool,
        record_activity: bool,
    ) -> Result<AddedEntries, WorkflowError> {
        if additions.is_empty() {
            return Err(WorkflowError::Invalid(
                "Name at least one entry to add.".into(),
            ));
        }
        let receipt = self.receipt::<EditAccessLevel>(viewer, pipeline).await?;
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
            let op = DatabaseOp::Rows {
                table: overview.pipeline.pipeline.table_id,
                change: RowsChange::Insert {
                    rows: inserts,
                    ids: None,
                },
            };
            let (results, version) = self
                .apply(receipt, viewer, OpBatch::from(vec![op]), record_activity)
                .boxed()
                .await?;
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
        Ok(AddedEntries {
            added: views(&added),
            already_present: views(&already),
            version,
        })
    }
}
