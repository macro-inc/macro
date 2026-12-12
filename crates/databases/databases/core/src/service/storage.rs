//! Core storage uses the same planner, definitions, cells and journal as the app.

mod query;

use super::*;
use crate::catalog::{ColumnEntry, StorageTable};
use crate::journal::Restoration;
use crate::models::{AppliedOps, WritesOutcome};
use crate::ports::DatabaseStorage;
use crate::provisioning::DatabaseStorageProvisioner;
use crate::storage::{
    DatabaseStorageService, DatabaseStorageTransactions, NoStorageProjection, StorageRow,
    StorageRowProjection, StorageRows, StorageRowsQuery, StorageRowsRead, StorageTableRows,
};
use databases_types::{ColumnChange, ColumnKind, DatabaseOp, NewColumn};

/// A column as storage consumers see it, in the resource `database`.
fn column_detail(column: ColumnEntry, database: DatabaseId) -> ColumnDetail {
    ColumnDetail {
        sql_name: catalog::sql_identifier(column.name()),
        shared_outside_database: column.shared_outside(database),
        entity_property_status: column.entity_property_status,
        entity_property_target_name: column.entity_property_target_name,
        column: column.column,
        definition: column.definition,
        writable: column.writable,
    }
}

/// A row's cells keyed by the column placing each definition.
fn storage_row(
    row_id: RowId,
    cells: &HashMap<PropertyDefinitionId, PropertyValue>,
    columns: &[ColumnEntry],
) -> StorageRow {
    StorageRow {
        row_id,
        cells: columns
            .iter()
            .filter_map(|column| {
                cells
                    .get(&column.column.property_definition_id)
                    .cloned()
                    .map(|value| (column.column.id, value))
            })
            .collect(),
    }
}

impl<R, D, C, E, A, B> DatabasesServiceImpl<R, D, C, E, A, B>
where
    R: DatabasesRepo,
    D: ColumnDefinitionStore,
    C: CellStore,
    E: TableEventPublisher,
    A: AccessDirectory,
    B: MacroEventBroker,
{
    /// The columns of `tables` with their definitions, by table, then in
    /// display order. When `viewer` is supplied, entity-property columns
    /// hydrate live under `#13983` visibility for that viewer.
    async fn column_entries(
        &self,
        tables: &[TableId],
        viewer: Option<&Viewer>,
    ) -> Result<Vec<ColumnEntry>, DatabaseError> {
        let columns = self
            .repository
            .columns_for_tables(tables)
            .await
            .map_err(repository_error)?;
        let definition_ids: Vec<_> = columns
            .iter()
            .map(|column| column.property_definition_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let definitions: HashMap<_, _> = self
            .definitions
            .definitions(&definition_ids)
            .await
            .map_err(repository_error)?
            .into_iter()
            .map(|definition| (definition.definition.id, definition))
            .collect();
        let scope = viewer.map(DefinitionScope::from_viewer);
        let (target_definitions, visible_target_ids) = self
            .load_entity_property_targets(&columns, scope.as_ref())
            .await?;
        let mut by_table: HashMap<TableId, Vec<&crate::models::Column>> = HashMap::new();
        for column in &columns {
            by_table.entry(column.table_id).or_default().push(column);
        }
        let mut entries = Vec::with_capacity(columns.len());
        let mut seen = HashSet::with_capacity(tables.len());
        for table_id in tables {
            if !seen.insert(*table_id) {
                continue;
            }
            let Some(table_columns) = by_table.get(table_id) else {
                continue;
            };
            entries.extend(catalog::resolve_table_columns(
                table_columns,
                &definitions,
                &target_definitions,
                &visible_target_ids,
                true,
            ));
        }
        Ok(entries)
    }

    async fn storage_entries(
        &self,
        id: DatabaseId,
        viewer: Option<&Viewer>,
    ) -> Result<Vec<StorageTable>, DatabaseError> {
        let tables = self
            .repository
            .tables_for_databases(&[id])
            .await
            .map_err(repository_error)?;
        let ids: Vec<_> = tables.iter().map(|table| table.id).collect();
        let columns = self.column_entries(&ids, viewer).await?;
        let views = self
            .repository
            .views_for_tables(&ids)
            .await
            .map_err(repository_error)?;
        Ok(tables
            .into_iter()
            .map(|table| StorageTable {
                columns: columns
                    .iter()
                    .filter(|column| column.column.table_id == table.id)
                    .cloned()
                    .collect(),
                views: views
                    .iter()
                    .filter(|view| view.table_id == table.id)
                    .cloned()
                    .collect(),
                table,
            })
            .collect())
    }

    /// Hydrate live entity-property cells for `viewer` directly into `cells`
    /// when a hydrator is wired and at least one row is present.
    async fn hydrate_storage_entity_properties(
        &self,
        viewer: Option<&Viewer>,
        cells: &mut HashMap<RowId, HashMap<PropertyDefinitionId, PropertyValue>>,
    ) -> Result<(), DatabaseError> {
        let (Some(viewer), Some(hydrator)) = (viewer, self.entity_property_hydrator.as_ref())
        else {
            return Ok(());
        };
        if cells.is_empty() {
            return Ok(());
        }
        hydrator
            .hydrate_storage_cells(&viewer.user_id, cells)
            .await
            .map_err(DatabaseError::Repo)
    }
}

impl<R, D, C, E, A, B> DatabaseStorageService for DatabasesServiceImpl<R, D, C, E, A, B>
where
    R: DatabasesRepo,
    D: ColumnDefinitionStore,
    C: CellStore + DatabaseStorage,
    E: TableEventPublisher,
    A: AccessDirectory,
    B: MacroEventBroker,
{
    #[tracing::instrument(name = "database.storage.board_positions", skip_all, fields(database_id = %id, table_id = %table, view_id = %view), err)]
    async fn storage_view_positions(
        &self,
        id: DatabaseId,
        table: TableId,
        view: ViewId,
    ) -> Result<Vec<CardPosition>, DatabaseError> {
        let tables = self
            .repository
            .tables_for_databases(&[id])
            .await
            .map_err(repository_error)?;
        if !tables.iter().any(|entry| entry.id == table) {
            return Err(DatabaseError::NotFound);
        }
        let views = self
            .repository
            .views_for_tables(&[table])
            .await
            .map_err(repository_error)?;
        if !views.iter().any(|entry| entry.id == view) {
            return Err(DatabaseError::NotFound);
        }
        self.repository
            .view_positions(view)
            .await
            .map_err(repository_error)
    }

    async fn storage_tables(
        &self,
        id: DatabaseId,
        viewer: Option<&Viewer>,
    ) -> Result<Vec<TableDetail>, DatabaseError> {
        Ok(self
            .storage_entries(id, viewer)
            .await?
            .into_iter()
            .map(|entry| TableDetail {
                sql_name: catalog::sql_identifier(&entry.table.name),
                table: entry.table,
                columns: entry
                    .columns
                    .into_iter()
                    .map(|column| column_detail(column, id))
                    .collect(),
                views: entry.views,
            })
            .collect())
    }

    async fn storage_rows(
        &self,
        id: DatabaseId,
        table: TableId,
        request: StorageRowsQuery,
    ) -> Result<StorageRows, DatabaseError> {
        self.storage_rows_projected(id, table, None, request, &NoStorageProjection)
            .await
    }

    async fn storage_rows_projected<P: StorageRowProjection>(
        &self,
        id: DatabaseId,
        table: TableId,
        viewer: Option<&Viewer>,
        request: StorageRowsQuery,
        projection: &P,
    ) -> Result<StorageRows, DatabaseError> {
        const PAGE_SIZE: i64 = 500;
        let entry = self
            .storage_entries(id, viewer)
            .await?
            .into_iter()
            .find(|entry| entry.table.id == table)
            .ok_or(DatabaseError::NotFound)?;
        // Scan in bounded batches, then let the shared SQL engine apply the complete
        // view before paging. Sorting one fetched page would give incorrect results.
        let columns: Vec<_> = entry
            .columns
            .iter()
            .map(|column| column.column.id)
            .collect();
        let has_projection = columns
            .iter()
            .any(|column| projection.columns().contains(column));
        let project_before_query =
            has_projection && query::uses_columns(&entry, &request, projection.columns());
        let entity_property_columns: Vec<ColumnId> = entry
            .columns
            .iter()
            .filter(|column| column.column.is_entity_property())
            .map(|column| column.column.id)
            .collect();
        let has_entity_properties = viewer.is_some()
            && self.entity_property_hydrator.is_some()
            && !entity_property_columns.is_empty();
        let hydrate_entity_properties_before_query = has_entity_properties
            && query::uses_columns(&entry, &request, &entity_property_columns);
        let mut sorted_columns = Vec::new();
        if request.row_ids.is_none() {
            for key in &request.query.sort {
                if columns.contains(&key.column)
                    && projection.sort_columns().contains(&key.column)
                    && !sorted_columns.contains(&key.column)
                {
                    sorted_columns.push(key.column);
                }
            }
        }
        let mut after = None;
        let mut source = Vec::new();
        let mut values = HashMap::new();
        loop {
            let refs = self
                .cells
                .storage_row_page(table, after, PAGE_SIZE)
                .await
                .map_err(repository_error)?;
            if refs.is_empty() {
                break;
            }
            after = refs.last().map(|row| row.id);
            let refs: Vec<_> = refs
                .into_iter()
                .filter(|row| {
                    request
                        .row_ids
                        .as_ref()
                        .is_none_or(|ids| ids.contains(&row.id))
                })
                .collect();
            let ids: Vec<_> = refs.iter().map(|row| row.id).collect();
            let mut cells = self.cells.cells(&ids).await.map_err(repository_error)?;
            if hydrate_entity_properties_before_query {
                for row_id in &ids {
                    cells.entry(*row_id).or_default();
                }
                self.hydrate_storage_entity_properties(viewer, &mut cells)
                    .await?;
            }
            if project_before_query {
                let mut projected: Vec<_> = refs
                    .iter()
                    .map(|row| {
                        storage_row(
                            row.id,
                            cells.get(&row.id).unwrap_or(&HashMap::new()),
                            &entry.columns,
                        )
                    })
                    .collect();
                crate::storage::project_rows(&entry, projection, &mut projected).await?;
                for row in projected {
                    let values = cells.entry(row.row_id).or_default();
                    for column in &entry.columns {
                        let definition = column.column.property_definition_id;
                        match row.cells.get(&column.column.id) {
                            Some(value) => {
                                values.insert(definition, value.clone());
                            }
                            None => {
                                values.remove(&definition);
                            }
                        }
                    }
                }
            }
            for row in refs {
                let cells = cells.get(&row.id).cloned().unwrap_or_default();
                source.push(query::row(&row, &cells));
                values.insert(row.id, cells);
            }
        }
        let already_filtered = !sorted_columns.is_empty() && request.query.filter.is_some();
        if already_filtered {
            source = query::filter(&entry, source, &request)?;
        }
        let sort_ranks = if sorted_columns.is_empty() || source.len() <= 1 {
            HashMap::new()
        } else {
            let empty = HashMap::new();
            let rows_for_sort: Vec<_> = source
                .iter()
                .map(|row| {
                    storage_row(
                        row.id,
                        values.get(&row.id).unwrap_or(&empty),
                        &entry.columns,
                    )
                })
                .collect();
            projection.check_budget()?;
            let ranks = projection
                .sort_ranks(&sorted_columns, &rows_for_sort)
                .await?;
            projection.check_budget()?;
            ranks
        };
        let ordered = query::rows(
            &entry,
            source,
            &request,
            already_filtered,
            &sorted_columns,
            &sort_ranks,
        )?;
        let start = match request.after {
            Some(after) => {
                ordered
                    .iter()
                    .position(|id| *id == after)
                    .ok_or(DatabaseError::VersionConflict)?
                    + 1
            }
            None => 0,
        };
        let page: Vec<_> = ordered
            .iter()
            .skip(start)
            .take(PAGE_SIZE as usize)
            .copied()
            .collect();
        let next = page
            .last()
            .copied()
            .filter(|_| start + page.len() < ordered.len());
        let mut page_cells: HashMap<RowId, HashMap<PropertyDefinitionId, PropertyValue>> = page
            .iter()
            .map(|row_id| (*row_id, values.remove(row_id).unwrap_or_default()))
            .collect();
        if has_entity_properties && !hydrate_entity_properties_before_query {
            self.hydrate_storage_entity_properties(viewer, &mut page_cells)
                .await?;
        }
        let mut rows: Vec<_> = page
            .into_iter()
            .map(|row_id| {
                storage_row(
                    row_id,
                    &page_cells.remove(&row_id).unwrap_or_default(),
                    &entry.columns,
                )
            })
            .collect();
        if has_projection && !project_before_query {
            crate::storage::project_rows(&entry, projection, &mut rows).await?;
        }
        let version = self
            .repository
            .table_versions(&[table])
            .await
            .map_err(repository_error)?
            .get(&table)
            .copied()
            .ok_or(DatabaseError::NotFound)?;
        if version != entry.table.version {
            return Err(DatabaseError::VersionConflict);
        }
        Ok(StorageRows {
            rows,
            next,
            version,
        })
    }

    async fn storage_row_cells(
        &self,
        id: DatabaseId,
        table: TableId,
        rows: &[RowId],
    ) -> Result<Vec<StorageRow>, DatabaseError> {
        Ok(self
            .storage_tables_rows(
                &[StorageRowsRead {
                    database: id,
                    table,
                    rows: rows.to_vec(),
                }],
                None,
            )
            .await?
            .pop()
            .ok_or(DatabaseError::NotFound)?
            .rows)
    }

    async fn storage_tables_rows(
        &self,
        reads: &[StorageRowsRead],
        viewer: Option<&Viewer>,
    ) -> Result<Vec<StorageTableRows>, DatabaseError> {
        if reads.is_empty() {
            return Ok(Vec::new());
        }
        let mut databases: Vec<_> = reads.iter().map(|read| read.database).collect();
        databases.sort();
        databases.dedup();
        let tables = self
            .repository
            .tables_for_databases(&databases)
            .await
            .map_err(repository_error)?;
        let reads: Vec<_> = reads
            .iter()
            .filter(|read| {
                tables
                    .iter()
                    .any(|table| table.id == read.table && table.database_id == read.database)
            })
            .collect();
        if reads.is_empty() {
            return Ok(Vec::new());
        }
        let table_ids: Vec<_> = reads.iter().map(|read| read.table).collect();
        let columns = self.column_entries(&table_ids, viewer).await?;
        // A row counts only for the table it was asked for with.
        let asked: HashSet<_> = reads
            .iter()
            .flat_map(|read| read.rows.iter().map(|row| (read.table, *row)))
            .collect();
        let row_ids: Vec<_> = asked.iter().map(|(_, row)| *row).collect();
        let wanted: Vec<_> = self
            .repository
            .rows_in_tables(&table_ids, &row_ids)
            .await
            .map_err(repository_error)?
            .into_iter()
            .map(|(table, row)| (table, row.id))
            .filter(|wanted| asked.contains(wanted))
            .collect();
        let ids: Vec<_> = wanted.iter().map(|(_, row)| *row).collect();
        let mut cells = self.cells.cells(&ids).await.map_err(repository_error)?;
        if viewer.is_some()
            && self.entity_property_hydrator.is_some()
            && columns
                .iter()
                .any(|column| column.column.is_entity_property())
        {
            for row_id in &ids {
                cells.entry(*row_id).or_default();
            }
            self.hydrate_storage_entity_properties(viewer, &mut cells)
                .await?;
        }
        let empty = HashMap::new();
        reads
            .into_iter()
            .map(|read| {
                let columns: Vec<_> = columns
                    .iter()
                    .filter(|column| column.column.table_id == read.table)
                    .cloned()
                    .collect();
                // Only this read's rows, even when another read names the
                // same table.
                let named: HashSet<_> = read.rows.iter().collect();
                let rows = wanted
                    .iter()
                    .filter(|(table, row)| *table == read.table && named.contains(row))
                    .map(|(_, row)| storage_row(*row, cells.get(row).unwrap_or(&empty), &columns))
                    .collect();
                let schema = StorageTable {
                    table: tables
                        .iter()
                        .find(|table| table.id == read.table)
                        .cloned()
                        .ok_or(DatabaseError::NotFound)?,
                    columns: columns.clone(),
                    views: Vec::new(),
                };
                Ok(StorageTableRows {
                    schema,
                    table: read.table,
                    columns: columns
                        .into_iter()
                        .map(|column| column_detail(column, read.database))
                        .collect(),
                    rows,
                })
            })
            .collect()
    }

    async fn apply_storage_ops(
        &self,
        id: DatabaseId,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<AppliedOps, DatabaseError> {
        refuse_external_bindings(&batch)?;
        for _ in 0..ops::MAX_PLANNING_ATTEMPTS {
            let entries = self.storage_entries(id, Some(&viewer)).await?;
            let (writes, planner) = self
                .prepare_storage_batch(id, &entries, &viewer, &batch, &Restoration::default())
                .await?;
            let outcome = self
                .cells
                .apply_storage_writes(&writes)
                .await
                .map_err(repository_error)?;
            if matches!(outcome, WritesOutcome::SchemaMoved(_)) {
                continue;
            }
            return planner.finish(&entries, &batch, &writes, outcome);
        }
        Err(DatabaseError::VersionConflict)
    }
}

/// External `Existing` property bindings and cross-resource relations require
/// host-level authorization outside shared storage. Live `EntityProperty`
/// columns are authorized directly in `prepare_storage_batch` against `viewer`
/// under `#13983` definition visibility and source-column applicability rules.
fn refuse_external_bindings(batch: &OpBatch) -> Result<(), DatabaseError> {
    for (index, op) in batch.ops.iter().enumerate() {
        if matches!(
            op,
            DatabaseOp::Column {
                change: ColumnChange::Create {
                    definition: NewColumn::Existing { .. },
                    ..
                },
                ..
            } | DatabaseOp::Column {
                change: ColumnChange::Create {
                    definition: NewColumn::New {
                        kind: ColumnKind::Relation { .. },
                        ..
                    },
                    ..
                },
                ..
            } | DatabaseOp::Column {
                change: ColumnChange::ChangeType {
                    to: ColumnKind::Relation { .. }
                },
                ..
            }
        ) {
            return Err(DatabaseError::InvalidOp(crate::models::OpRefusal {
                op: index,
                row: None,
                column: None,
                taken: None,
                reason: "This column type is not supported in this table".into(),
            }));
        }
    }
    Ok(())
}

impl<R, D, C, E, A, B> DatabaseStorageTransactions for DatabasesServiceImpl<R, D, C, E, A, B>
where
    R: DatabasesRepo,
    D: ColumnDefinitionStore,
    C: CellStore + DatabaseStorageProvisioner,
    E: TableEventPublisher,
    A: AccessDirectory,
    B: MacroEventBroker,
{
    type Transaction = C::Transaction;

    /// The span records only the kind of a failure: a refused op's message
    /// quotes the cell value it refused (an imported URL, say), so `err`
    /// would put source text in telemetry (CS-22).
    #[tracing::instrument(name = "database.storage.apply_in", skip_all, fields(database_id = %id, ops = batch.ops.len(), error.kind = tracing::field::Empty))]
    async fn apply_storage_ops_in(
        &self,
        transaction: &mut Self::Transaction,
        id: DatabaseId,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<AppliedOps, DatabaseError> {
        let applied = self
            .apply_storage_ops_in_untraced(transaction, id, viewer, batch)
            .await;
        if let Err(error) = &applied {
            tracing::Span::current().record("error.kind", error.kind());
            tracing::error!(error.kind = error.kind(), "the storage batch was refused");
        }
        applied
    }
}

impl<R, D, C, E, A, B> DatabasesServiceImpl<R, D, C, E, A, B>
where
    R: DatabasesRepo,
    D: ColumnDefinitionStore,
    C: CellStore + DatabaseStorageProvisioner,
    E: TableEventPublisher,
    A: AccessDirectory,
    B: MacroEventBroker,
{
    async fn apply_storage_ops_in_untraced(
        &self,
        transaction: &mut C::Transaction,
        id: DatabaseId,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<AppliedOps, DatabaseError> {
        refuse_external_bindings(&batch)?;
        for _ in 0..ops::MAX_PLANNING_ATTEMPTS {
            let entries = self.storage_entries(id, Some(&viewer)).await?;
            let (writes, planner) = self
                .prepare_storage_batch(id, &entries, &viewer, &batch, &Restoration::default())
                .await?;
            let outcome = self
                .cells
                .apply_storage_writes_in(transaction, &writes)
                .await
                .map_err(repository_error)?;
            // The schema check runs before any write, so replanning is safe.
            if matches!(outcome, WritesOutcome::SchemaMoved(_)) {
                continue;
            }
            return planner.finish(&entries, &batch, &writes, outcome);
        }
        Err(DatabaseError::VersionConflict)
    }
}
