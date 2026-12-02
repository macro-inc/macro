//! Service internals the adapter tests reach, never production callers.

use macro_event_broker_core::MacroEventBroker;

use super::DatabasesServiceImpl;
use crate::journal::Restoration;
use crate::models::{AppliedOps, DatabaseError, OpBatch, Viewer};
use crate::ports::{
    AccessDirectory, CellStore, ColumnDefinitionStore, DatabasesRepo, TableEventPublisher,
};
use entity_access_core::models::{EditAccessLevel, EntityAccessReceipt};

impl<Repository, Definitions, Cells, Events, Access, Broker>
    DatabasesServiceImpl<Repository, Definitions, Cells, Events, Access, Broker>
where
    Repository: DatabasesRepo,
    Definitions: ColumnDefinitionStore,
    Cells: CellStore,
    Events: TableEventPublisher,
    Access: AccessDirectory,
    Broker: MacroEventBroker,
{
    /// Applies a batch as an undo does, restoring rows under `restoration`.
    #[doc(hidden)]
    pub async fn apply_batch_for_test(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
        viewer: &Viewer,
        batch: &OpBatch,
        restoration: &Restoration,
    ) -> Result<AppliedOps, DatabaseError> {
        self.apply_batch(receipt, viewer, batch, restoration, None)
            .await
    }
}
