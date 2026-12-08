//! Row changes alone, for a host that accepts them for a database it keeps.

use super::*;
use crate::models::OpRefusal;
use crate::ports::DatabaseRowWrites;
use databases_types::DatabaseOp;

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
    #[tracing::instrument(skip_all, fields(ops = batch.ops.len(), error_kind = tracing::field::Empty))]
    async fn apply_row_ops(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<Vec<databases_types::OpResult>, DatabaseError> {
        let result = if let Some(op) = batch
            .ops
            .iter()
            .position(|op| !matches!(op, DatabaseOp::Rows { .. }))
        {
            Err(DatabaseError::InvalidOp(OpRefusal {
                op,
                row: None,
                column: None,
                taken: None,
                reason: "only row inserts, updates and deletes are accepted here; \
                         changing tables, columns, options or views needs edit access"
                    .into(),
            }))
        } else {
            self.apply_ops(receipt, viewer, batch).await
        };
        result.inspect_err(|error| {
            tracing::Span::current().record("error_kind", error.kind());
        })
    }
}
