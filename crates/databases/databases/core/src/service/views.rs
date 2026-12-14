//! Views outside the ops: a board's card positions, and what removing or
//! retyping a column does to the views that refer to it.

use chrono::{DateTime, Utc};

use super::*;
use crate::models::{DatabaseView, ViewId};
use databases_types::views::ViewLayout;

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
    pub(super) async fn board_positions(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        view_id: ViewId,
    ) -> Result<Vec<CardPosition>, DatabaseError> {
        let database_id = receipt_database_id(&receipt)?;
        let (database, tables) = self
            .repository
            .get_database(database_id)
            .await
            .map_err(repository_error)?
            .ok_or(DatabaseError::NotFound)?;
        if database.trashed_at.is_some() {
            return Err(DatabaseError::NotFound);
        }
        let table_ids: Vec<TableId> = tables.iter().map(|table| table.id).collect();
        let views = self
            .repository
            .views_for_tables(&table_ids)
            .await
            .map_err(repository_error)?;
        if !views.iter().any(|view| view.id == view_id) {
            return Err(DatabaseError::NotFound);
        }
        self.repository
            .view_positions(view_id)
            .await
            .map_err(repository_error)
    }
}

/// The views of a table that refer to `column`, rewritten without it, for
/// the column's removal: not in their query, layout or display settings. A board titled by it is titled by `next_title`,
/// the table's first column once `column` is gone. A board grouped by it
/// has nothing else to group by, so the removal waits for the board to go
/// or regroup.
pub(super) fn views_without_column(
    views: &[DatabaseView],
    column: ColumnId,
    next_title: Option<ColumnId>,
    now: DateTime<Utc>,
) -> Result<Vec<DatabaseView>, SchemaError> {
    views
        .iter()
        .filter_map(|view| {
            let Some(layout) = view.layout.without_column(column, next_title) else {
                return Some(Err(match view.layout {
                    ViewLayout::Timeline { .. } => SchemaError::TimelineSpansRemovedColumn {
                        timeline: view.name.clone(),
                    },
                    _ => SchemaError::BoardGroupsByRemovedColumn {
                        board: view.name.clone(),
                    },
                }));
            };
            let query = view.query.without_column(column);
            let display = view
                .display
                .as_ref()
                .map(|display| display.without_column(column));
            (query != view.query || layout != view.layout || display != view.display).then(|| {
                Ok(DatabaseView {
                    query,
                    layout,
                    display,
                    updated_at: now,
                    ..view.clone()
                })
            })
        })
        .collect()
}

/// The views of a table whose filters test `column`, rewritten without
/// those tests, for a change of the column's type: they tested values the
/// column no longer holds. A timeline grouped by it stops grouping. A board
/// grouped by it, or a timeline spanning it, must go or change first.
pub(super) fn views_without_tests_of(
    views: &[DatabaseView],
    column: ColumnId,
    now: DateTime<Utc>,
) -> Result<Vec<DatabaseView>, SchemaError> {
    views
        .iter()
        .filter_map(|view| {
            let Some(layout) = view.layout.retyping(column) else {
                return Some(Err(match view.layout {
                    ViewLayout::Timeline { .. } => SchemaError::TimelineSpansRetypedColumn {
                        timeline: view.name.clone(),
                    },
                    _ => SchemaError::BoardGroupsByRetypedColumn {
                        board: view.name.clone(),
                    },
                }));
            };
            let query = view.query.without_tests_of(column);
            (query != view.query || layout != view.layout).then(|| {
                Ok(DatabaseView {
                    query,
                    layout,
                    updated_at: now,
                    ..view.clone()
                })
            })
        })
        .collect()
}
