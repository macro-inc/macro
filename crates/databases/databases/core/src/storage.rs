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
    pub(crate) schema: crate::catalog::StorageTable,
}

impl StorageTableRows {
    /// Apply authorized host values and refresh formulas that depend on them in memory.
    pub async fn project<P: StorageRowProjection>(
        &mut self,
        projection: &P,
    ) -> Result<(), DatabaseError> {
        project_rows(&self.schema, projection, &mut self.rows).await
    }
}

/// A query over one authorized storage table.
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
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
    /// Refuse further work when the host's request-wide projection budget is exhausted.
    fn check_budget(&self) -> Result<(), DatabaseError>;
    /// Replace computed cells; remove denied values rather than preserving stored ones.
    fn project(
        &self,
        columns: &[ColumnId],
        rows: &mut [StorageRow],
    ) -> impl Future<Output = Result<(), DatabaseError>> + Send;
    /// Columns whose sort order this host supplies per row, leaving cell values and filters unchanged.
    fn sort_columns(&self) -> &[ColumnId] {
        &[]
    }
    /// Relative ascending ranks for `sorted_columns`; absent rows sort last in both directions.
    fn sort_ranks(
        &self,
        _sorted_columns: &[ColumnId],
        _rows: &[StorageRow],
    ) -> impl Future<Output = Result<HashMap<(ColumnId, RowId), u64>, DatabaseError>> + Send {
        std::future::ready(Ok(HashMap::new()))
    }
}

/// Project before evaluating derived cells; viewer-specific inputs and outputs
/// are never written back to shared storage.
pub(crate) async fn project_rows<P: StorageRowProjection>(
    schema: &crate::catalog::StorageTable,
    projection: &P,
    rows: &mut [StorageRow],
) -> Result<(), DatabaseError> {
    let columns: Vec<_> = schema
        .columns
        .iter()
        .map(|column| column.column.id)
        .collect();
    projection.check_budget()?;
    projection.project(&columns, rows).await?;
    let inputs: Vec<_> = schema
        .columns
        .iter()
        .filter(|column| projection.columns().contains(&column.column.id))
        .map(|column| column.column.property_definition_id)
        .collect();
    let Some(derivation) = crate::derivation::Derivation::fed_by(schema, &inputs) else {
        return projection.check_budget();
    };
    let outputs: HashMap<_, _> = schema
        .columns
        .iter()
        .map(|column| (column.column.property_definition_id, column.column.id))
        .collect();
    for row in rows {
        projection.check_budget()?;
        let values = schema
            .columns
            .iter()
            .filter_map(|column| {
                row.cells
                    .get(&column.column.id)
                    .cloned()
                    .map(|value| (column.column.property_definition_id, value))
            })
            .collect();
        for (definition, value) in derivation.cells(&values) {
            let Some(column) = outputs.get(&definition) else {
                continue;
            };
            match value {
                Some(value) => {
                    row.cells.insert(*column, value);
                }
                None => {
                    row.cells.remove(column);
                }
            }
        }
    }
    projection.check_budget()
}

/// An ordinary storage read has no host-computed cells.
pub struct NoStorageProjection;

impl StorageRowProjection for NoStorageProjection {
    fn check_budget(&self) -> Result<(), DatabaseError> {
        Ok(())
    }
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
    /// Read schema from an authorized core resource. When `viewer` is supplied,
    /// live entity-property columns hydrate their target definition and status
    /// under `#13983` visibility for that viewer.
    fn storage_tables(
        &self,
        id: DatabaseId,
        viewer: Option<&Viewer>,
    ) -> impl Future<Output = Result<Vec<TableDetail>, DatabaseError>> + Send;
    /// Read a page from a table in the authorized resource.
    fn storage_rows(
        &self,
        id: DatabaseId,
        table: TableId,
        query: StorageRowsQuery,
    ) -> impl Future<Output = Result<StorageRows, DatabaseError>> + Send;
    /// Query with authorized host-computed cells, before filtering, sorting and paging.
    /// When `viewer` is supplied, entity-property columns are hydrated per viewer
    /// under entity access and `#13983` definition visibility.
    fn storage_rows_projected<P: StorageRowProjection>(
        &self,
        id: DatabaseId,
        table: TableId,
        viewer: Option<&Viewer>,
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
    /// rows are read, and no views. When `viewer` is supplied, entity-property
    /// columns and cells are hydrated per viewer.
    fn storage_tables_rows(
        &self,
        reads: &[StorageRowsRead],
        viewer: Option<&Viewer>,
    ) -> impl Future<Output = Result<Vec<StorageTableRows>, DatabaseError>> + Send;
    /// Validate typed operations with the shared planner, then commit through
    /// `DatabaseStorage`. Live entity-property columns are authorized against
    /// `viewer` using the same `#13983` visibility and applicability rules as
    /// standalone databases; external `Existing` bindings and cross-resource
    /// relations require a host capability and are not accepted here.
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
