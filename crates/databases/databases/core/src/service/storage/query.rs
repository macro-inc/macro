//! Reuse the database query compiler and fold for host-owned storage reads.
use crate::{
    catalog::{StorageTable, engine_table},
    models::{DatabaseError, RowRef},
    storage::StorageRowsQuery,
};
use database_sql_engine::{Catalog, Cell, Row};
use databases_types::{
    DateRange, OptionId, RowId, ViewId,
    views::{DatabaseView, ViewLayout},
};
use properties_types::service::property_value::PropertyValue;
use std::collections::HashMap;

pub(super) fn row(row: &RowRef, cells: &HashMap<uuid::Uuid, PropertyValue>) -> Row {
    Row {
        id: row.id,
        position: Some(row.position.clone()),
        cells: cells
            .iter()
            .map(|(id, value)| {
                (
                    *id,
                    match value {
                        PropertyValue::Bool(value) => Cell::Bool(*value),
                        PropertyValue::Num(value) => Cell::Number(*value),
                        PropertyValue::Str(value) => Cell::Text(value.clone()),
                        PropertyValue::Date(value) => Cell::Date(value.at()),
                        PropertyValue::DateRange(range) => Cell::DateRange(DateRange {
                            start: range.start(),
                            end: range.end(),
                        }),
                        PropertyValue::SelectOption(ids) => {
                            Cell::Options(ids.iter().copied().map(OptionId::from_uuid).collect())
                        }
                        PropertyValue::EntityRef(refs) => Cell::Entities(
                            refs.iter()
                                .map(|reference| reference.entity_id.clone())
                                .collect(),
                        ),
                        PropertyValue::Link(urls) => Cell::Text(urls.join(" ")),
                    },
                )
            })
            .collect(),
    }
}

pub(super) fn filter(
    entry: &StorageTable,
    rows: Vec<Row>,
    request: &StorageRowsQuery,
) -> Result<Vec<Row>, DatabaseError> {
    if request.row_ids.is_some() || request.query.filter.is_none() || rows.is_empty() {
        return Ok(rows);
    }
    let catalog = Catalog {
        scope: None,
        tables: vec![engine_table(entry, "")],
    };
    let now = chrono::Utc::now();
    let view = DatabaseView {
        id: ViewId::generate(),
        database_id: entry.table.database_id,
        table_id: entry.table.id,
        name: String::new(),
        position: entry.table.position.clone(),
        query: databases_types::views::ViewQuery {
            filter: request.query.filter.clone(),
            sort: vec![],
        },
        layout: ViewLayout::Table { columns: vec![] },
        created_at: now,
        updated_at: now,
        display: None,
    };
    let select = database_sql_engine::compile_view(&view, &catalog).map_err(|error| {
        DatabaseError::InvalidOp(crate::models::OpRefusal {
            op: 0,
            row: None,
            column: None,
            taken: None,
            reason: error.to_string(),
        })
    })?;
    let predicate = select.where_.clone();
    let mut plan = database_sql_engine::split(&catalog, select);
    plan.residual = predicate;
    let keep: std::collections::HashSet<RowId> =
        database_sql_engine::fold_relations(&catalog, &plan, vec![rows.clone()])
            .1
            .into_iter()
            .collect();
    Ok(rows
        .into_iter()
        .filter(|row| keep.contains(&row.id))
        .collect())
}

pub(super) fn rows(
    entry: &StorageTable,
    mut rows: Vec<Row>,
    request: &StorageRowsQuery,
    already_filtered: bool,
    sorted_columns: &[databases_types::ColumnId],
    sort_ranks: &HashMap<(databases_types::ColumnId, RowId), u64>,
) -> Result<Vec<RowId>, DatabaseError> {
    let mut table = engine_table(entry, "");
    let mut query = if request.row_ids.is_some() {
        Default::default()
    } else {
        let mut query = request.query.clone();
        if already_filtered {
            query.filter = None;
        }
        query
    };
    for &column in sorted_columns {
        let synthetic_placement = databases_types::ColumnId::generate();
        let synthetic = synthetic_placement.into_uuid();
        table.columns.push(database_sql_engine::catalog::Column {
            id: synthetic,
            placement: synthetic_placement,
            name: format!("__sort_rank_{synthetic}"),
            kind: database_sql_engine::catalog::ColumnKind::Number,
            formula: None,
            read_only: false,
        });
        for row in &mut rows {
            if let Some(&rank) = sort_ranks.get(&(column, row.id)) {
                row.cells.insert(synthetic, Cell::Number(rank as f64));
            }
        }
        for key in &mut query.sort {
            if key.column == column {
                key.column = synthetic_placement;
            }
        }
    }
    let catalog = Catalog {
        scope: None,
        tables: vec![table],
    };
    let now = chrono::Utc::now();
    let view = DatabaseView {
        id: ViewId::generate(),
        database_id: entry.table.database_id,
        table_id: entry.table.id,
        name: String::new(),
        position: entry.table.position.clone(),
        query,
        layout: ViewLayout::Table { columns: vec![] },
        created_at: now,
        updated_at: now,
        display: None,
    };
    let select = database_sql_engine::compile_view(&view, &catalog).map_err(|error| {
        DatabaseError::InvalidOp(crate::models::OpRefusal {
            op: 0,
            row: None,
            column: None,
            taken: None,
            reason: error.to_string(),
        })
    })?;
    let filter = select.where_.clone();
    let mut plan = database_sql_engine::split(&catalog, select);
    // Storage supplies unfiltered rows, so evaluate even predicates the SQL
    // planner would normally push into its external row source.
    plan.residual = filter;
    Ok(database_sql_engine::fold_relations(&catalog, &plan, vec![rows]).1)
}

/// Retained rows ignore the view. Ordinary pages need computed values before the
/// fold only when their query (including a derived key) reads those values.
pub(super) fn uses_columns(
    entry: &StorageTable,
    request: &StorageRowsQuery,
    columns: &[databases_types::ColumnId],
) -> bool {
    use databases_types::views::{FilterGroup, FilterNode};
    fn filter_reads(group: &FilterGroup, columns: &[databases_types::ColumnId]) -> bool {
        group.conditions.iter().any(|node| match node {
            FilterNode::Condition(condition) => columns.contains(&condition.column),
            FilterNode::Group(group) => filter_reads(group, columns),
        })
    }
    if request.row_ids.is_some() {
        return false;
    }
    let definitions: Vec<_> = entry
        .columns
        .iter()
        .filter(|column| columns.contains(&column.column.id))
        .map(|column| column.column.property_definition_id)
        .collect();
    let mut dependencies = columns.to_vec();
    if let Some(derived) = crate::derivation::Derivation::fed_by(entry, &definitions) {
        let outputs = derived.outputs();
        dependencies.extend(
            entry
                .columns
                .iter()
                .filter(|column| outputs.contains(&column.column.property_definition_id))
                .map(|column| column.column.id),
        );
    }
    request
        .query
        .sort
        .iter()
        .any(|key| dependencies.contains(&key.column))
        || request
            .query
            .filter
            .as_ref()
            .is_some_and(|group| filter_reads(group, &dependencies))
}
