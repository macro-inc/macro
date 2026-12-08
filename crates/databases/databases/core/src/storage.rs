//! Typed access to reusable storage for domains that own authorization and lifecycle.

use std::collections::HashMap;

use properties_types::service::property_value::PropertyValue;
use serde::{Deserialize, Serialize};

use super::models::{
    AppliedOps, CardPosition, ColumnDetail, ColumnId, DatabaseError, DatabaseId, OpBatch, RowId,
    TableDetail, TableId, TableVersion, ViewId, Viewer,
};

/// One storage row, with cells keyed by column placement.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StorageRow {
    /// Row identity, independent of any referenced entity.
    pub row_id: RowId,
    /// Populated cells.
    pub cells: HashMap<ColumnId, PropertyValue>,
}

/// A bounded page of rows at a table version.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StorageRows {
    /// Rows in the requested view's order.
    pub rows: Vec<StorageRow>,
    /// Cursor for another page, if present.
    pub next: Option<RowId>,
    /// Table version when the read began.
    pub version: TableVersion,
}

/// Some rows of one table in an authorized resource, for
/// [`DatabaseStorageService::storage_tables_rows`].
#[derive(Debug, Clone)]
pub struct StorageRowsRead {
    /// The authorized resource.
    pub database: DatabaseId,
    /// A table of that resource.
    pub table: TableId,
    /// The rows to read.
    pub rows: Vec<RowId>,
}

/// One table's columns and those of the asked-for rows that belong to it.
#[derive(Debug)]
pub struct StorageTableRows {
    /// The table.
    pub table: TableId,
    /// Columns in display order, as [`DatabaseStorageService::storage_tables`]
    /// describes them.
    pub columns: Vec<ColumnDetail>,
    /// The rows, in the table's row order.
    pub rows: Vec<StorageRow>,
}

/// A query over one authorized storage table.
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StorageRowsQuery {
    /// Continue after this row in the filtered, sorted result.
    pub after: Option<RowId>,
    /// The common database filter and sort semantics.
    #[serde(default)]
    pub query: databases_types::views::ViewQuery,
    /// Read these retained rows regardless of the active filter.
    pub row_ids: Option<Vec<RowId>>,
}

/// A trusted host's computed cells. Values must already obey its viewer's access.
/// Applied before filtering/ordering when the query uses these cells, otherwise
/// only to the returned page.
pub trait StorageRowProjection: Sync {
    /// The placements this projection owns; other stored cells remain untouched.
    fn columns(&self) -> &[ColumnId];
    /// Replace computed cells; remove denied values rather than preserving stored ones.
    fn project(
        &self,
        columns: &[ColumnId],
        rows: &mut [StorageRow],
    ) -> impl Future<Output = Result<(), DatabaseError>> + Send;
}

/// An ordinary storage read has no host-computed cells.
pub struct NoStorageProjection;

impl StorageRowProjection for NoStorageProjection {
    fn columns(&self) -> &[ColumnId] {
        &[]
    }
    async fn project(&self, _: &[ColumnId], _: &mut [StorageRow]) -> Result<(), DatabaseError> {
        Ok(())
    }
}

/// Trusted domain capability. Consumers enforce access and hold their own
/// lifecycle guard through each call. This never creates a database app entity.
pub trait DatabaseStorageService: Send + Sync + 'static {
    /// Read saved card positions for a view in the authorized resource and table.
    fn storage_view_positions(
        &self,
        id: DatabaseId,
        table: TableId,
        view: ViewId,
    ) -> impl Future<Output = Result<Vec<CardPosition>, DatabaseError>> + Send;
    /// Read schema from an authorized core resource.
    fn storage_tables(
        &self,
        id: DatabaseId,
    ) -> impl Future<Output = Result<Vec<TableDetail>, DatabaseError>> + Send;
    /// Read a page from a table in the authorized resource.
    fn storage_rows(
        &self,
        id: DatabaseId,
        table: TableId,
        query: StorageRowsQuery,
    ) -> impl Future<Output = Result<StorageRows, DatabaseError>> + Send;
    /// Query with authorized host-computed cells, before filtering, sorting and paging.
    fn storage_rows_projected<P: StorageRowProjection>(
        &self,
        id: DatabaseId,
        table: TableId,
        query: StorageRowsQuery,
        projection: &P,
    ) -> impl Future<Output = Result<StorageRows, DatabaseError>> + Send;
    /// Read the cells of those of `rows` that belong to a table in the
    /// authorized resource, in the table's row order. Unlike
    /// [`Self::storage_rows`], only these rows' cells are read.
    fn storage_row_cells(
        &self,
        id: DatabaseId,
        table: TableId,
        rows: &[RowId],
    ) -> impl Future<Output = Result<Vec<StorageRow>, DatabaseError>> + Send;
    /// For each read, its table's columns and the cells of those of its rows
    /// that belong to the table, with the same few statements however many
    /// tables are read. A read whose table is not in its resource is left out.
    /// Two reads of one table each get only their own rows. Only the named
    /// rows are read, and no views.
    fn storage_tables_rows(
        &self,
        reads: &[StorageRowsRead],
    ) -> impl Future<Output = Result<Vec<StorageTableRows>, DatabaseError>> + Send;
    /// Validate typed operations with the shared planner, then commit through
    /// `DatabaseStorage`. External property bindings and cross-resource relations
    /// require a host capability and are not accepted by this entry point.
    fn apply_storage_ops(
        &self,
        id: DatabaseId,
        viewer: Viewer,
        batch: OpBatch,
    ) -> impl Future<Output = Result<AppliedOps, DatabaseError>> + Send;
}

/// [`DatabaseStorageService`] writes committed with a consumer's own
/// transaction, so a domain changing rows of several owners commits them
/// together. The batch is planned from committed state and applied under the
/// transaction's locks.
pub trait DatabaseStorageTransactions: DatabaseStorageService {
    /// Opaque transaction supplied by the storage adapter.
    type Transaction: Send;
    /// As [`DatabaseStorageService::apply_storage_ops`], in `transaction`. On
    /// any error the batch may be partly written there, so the caller must
    /// roll back instead of committing.
    fn apply_storage_ops_in(
        &self,
        transaction: &mut Self::Transaction,
        id: DatabaseId,
        viewer: Viewer,
        batch: OpBatch,
    ) -> impl Future<Output = Result<AppliedOps, DatabaseError>> + Send;
}
