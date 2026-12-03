//! A sync's table through the databases domain service, so its writes keep
//! that service's validation, journal and events.

use std::collections::HashSet;
use std::sync::Arc;

use databases::domain::catalog::{column_kind, option_display};
use databases::domain::models::{DatabaseError, OpBatch, SyncWriteFence, Viewer};
use databases::domain::ports::{DatabaseRowReads, DatabasesService, DatabasesSyncWrites};
use databases_types::{DatabaseId, DatabaseOp, OpResult, OptionId, RowId, TableId};
use entity_access::domain::models::{
    EditAccessLevel, EntityAccessReceipt, EntityType, ViewAccessLevel,
};

use database_syncs_core::columns::TableColumn;
use database_syncs_core::models::SyncId;
use database_syncs_core::ports::{SyncDatabase, SyncFence, SyncTable, SyncTables, WrittenRow};

/// [`SyncTables`] over the databases service.
#[derive(Debug)]
pub struct DatabasesServiceTables<Databases> {
    databases: Arc<Databases>,
}

impl<Databases> Clone for DatabasesServiceTables<Databases> {
    fn clone(&self) -> Self {
        Self {
            databases: self.databases.clone(),
        }
    }
}

impl<Databases> DatabasesServiceTables<Databases> {
    /// Tables of the databases `databases` keeps.
    pub fn new(databases: Arc<Databases>) -> Self {
        Self { databases }
    }
}

/// Rows as `database_sync_fenced_write` records them.
pub(crate) fn ledger_rows(written: &[WrittenRow]) -> serde_json::Value {
    serde_json::Value::Array(
        written
            .iter()
            .map(|row| {
                serde_json::json!({
                    "external_id": row.external_id,
                    "row_id": row.row_id.as_uuid(),
                    "fingerprint": hex::encode(row.fingerprint),
                    "revision": row.revision,
                })
            })
            .collect(),
    )
}

/// A read the syncs service has already decided may happen: it reads the
/// schema and rows of a database whose creator it holds an edit receipt for.
fn internal_view(database_id: DatabaseId) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::dangerously_assert_internal_user(
        &database_id.to_string(),
        EntityType::Database,
    )
}

impl<Databases> SyncTables for DatabasesServiceTables<Databases>
where
    Databases: DatabasesService + DatabasesSyncWrites + DatabaseRowReads,
{
    async fn database(
        &self,
        database_id: DatabaseId,
    ) -> Result<Option<SyncDatabase>, DatabaseError> {
        let detail = match self
            .databases
            .get_database(internal_view(database_id))
            .await
        {
            Ok(detail) => detail,
            Err(DatabaseError::NotFound) => return Ok(None),
            Err(error) => return Err(error),
        };
        if detail.database.trashed_at.is_some() {
            return Ok(None);
        }
        Ok(Some(SyncDatabase {
            tables: detail
                .tables
                .into_iter()
                .map(|table| SyncTable {
                    id: table.table.id,
                    name: table.table.name.clone(),
                    columns: table
                        .columns
                        .iter()
                        .map(|column| TableColumn {
                            id: column.column.id,
                            name: column.name().to_string(),
                            kind: column_kind(&column.column, &column.definition),
                            options: column
                                .definition
                                .property_options
                                .iter()
                                .map(|option| {
                                    (
                                        OptionId::from_uuid(option.id),
                                        option_display(&option.value),
                                    )
                                })
                                .collect(),
                        })
                        .collect(),
                })
                .collect(),
        }))
    }

    async fn existing_rows(
        &self,
        database_id: DatabaseId,
        table_id: TableId,
        rows: &[RowId],
    ) -> Result<HashSet<RowId>, DatabaseError> {
        if rows.is_empty() {
            return Ok(HashSet::new());
        }
        Ok(self
            .databases
            .cells_of_rows(internal_view(database_id), table_id, rows)
            .await?
            .into_keys()
            .collect())
    }

    async fn apply_claimed(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: Viewer,
        ops: Vec<DatabaseOp>,
        claim: SyncId,
    ) -> Result<Vec<OpResult>, DatabaseError> {
        self.databases
            .apply_sync_ops(
                receipt,
                viewer,
                OpBatch::from(ops),
                Some(SyncWriteFence::Claim { sync_id: claim }),
            )
            .await
    }

    async fn apply_fenced(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        viewer: Viewer,
        ops: Vec<DatabaseOp>,
        fence: SyncFence<'_>,
    ) -> Result<Vec<OpResult>, DatabaseError> {
        let ledger_rows = ledger_rows(fence.written);
        self.databases
            .apply_sync_ops(
                receipt,
                viewer,
                OpBatch::from(ops),
                Some(SyncWriteFence::Lease {
                    sync_id: fence.sync_id,
                    lease: fence.lease,
                    ledger_rows,
                }),
            )
            .await
    }
}
