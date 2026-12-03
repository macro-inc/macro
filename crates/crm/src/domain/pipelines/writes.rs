//! Shared authorization and storage validation for manual and import writes.

use super::*;

impl<R, D, A, S> PipelineServiceImpl<R, D, A, S>
where
    R: PipelineRepo,
    D: DatabaseStorageTransactions<Transaction = R::Guard>,
    A: EntityAccessService + AccessiblePipelines,
    S: StageDefinitionStore,
{
    pub(super) async fn apply_ops_with_activity(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        acting_bot: Option<BotId>,
        mut batch: OpBatch,
        record_activity: bool,
    ) -> Result<AppliedOps, PipelineError> {
        use models_databases::{DatabaseOp, TableChange};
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
        if let Some(record_type) = pipeline.record_type {
            for id in primary_references(&pipeline, record_type, &batch)? {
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
        let (guard, pipeline) = self
            .repo
            .lock_write(pipeline.id)
            .await
            .map_err(storage)?
            .ok_or(PipelineError::NotFound)?;
        // The guard carries current sharing metadata without acquiring another
        // pool connection while its transaction holds the pipeline lock.
        // Insert defaults come first so they can satisfy a stage's required fields.
        // The table read for them also serves the stage rules.
        let mut table = None;
        if pipeline.commercial_fields.has_system_fields() {
            let loaded = self.pipeline_table(&pipeline).await?;
            pipeline.commercial_fields.prepare(&loaded, &mut batch)?;
            table = Some(loaded);
        }
        self.validate_stage_requirements(&pipeline, table, &mut batch)
            .await?;
        let attribution = match viewer.acting_bot {
            Some(bot) => activity::Attribution::delegated(
                activity::Actor::new_from_bot(bot),
                viewer.user_id.clone(),
            ),
            None => crate::domain::auth::activity_attribution(&receipt)?,
        };
        self.repo
            .apply_ops(
                guard,
                &*self.databases,
                &pipeline,
                viewer,
                batch,
                record_activity.then_some(attribution),
            )
            .await
    }
}
