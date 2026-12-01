//! Row changes alone, for a host that accepts them for a database it keeps.

use super::*;
use crate::domain::models::{AppliedOps, OpRefusal};
use crate::domain::ports::DatabaseRowWrites;
use models_databases::DatabaseOp;

impl<Repository, Definitions, Cells, Events, Access, Broker> DatabaseRowWrites
    for DatabasesServiceImpl<Repository, Definitions, Cells, Events, Access, Broker>
where
    Repository: DatabasesRepo,
    Definitions: ColumnDefinitionStore,
    Cells: CellStore,
    Events: TableEventPublisher,
    Access: AccessDirectory,
    Broker: MacroEventBroker,
{
    #[tracing::instrument(skip_all, fields(ops = batch.ops.len()), err)]
    async fn apply_row_ops(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<AppliedOps, DatabaseError> {
        if let Some(op) = batch
            .ops
            .iter()
            .position(|op| !matches!(op, DatabaseOp::Rows { .. }))
        {
            return Err(DatabaseError::InvalidOp(OpRefusal {
                op,
                row: None,
                column: None,
                taken: None,
                reason: "only row inserts, updates and deletes are accepted here; \
                         changing tables, columns, options or views needs edit access"
                    .into(),
            }));
        }
        self.apply_ops_with_changes(receipt, viewer, batch).await
    }
}
