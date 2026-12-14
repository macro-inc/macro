//! A table view's display settings over the fakes: kept apart from its
//! layout, so an editor that sends only the layout leaves them, and
//! rewritten with the columns they name when a column goes or the database
//! is duplicated.

use databases_types::views::{
    Calculation, NewView, RequestedLayout, RowHeight, SavedCalculation, ViewColumn, ViewDisplay,
    ViewLayout, ViewQuery,
};

use super::*;
use crate::duplicate::DatabaseDuplicateService;

/// Pinned name, hidden status, medium rows, and a sum of plus ones.
fn guest_display(seeded: &Seeded) -> ViewDisplay {
    ViewDisplay {
        pinned_columns: 1,
        hidden_columns: vec![seeded.status_column.id],
        row_height: RowHeight::Medium,
        stripes: Some(true),
        calculations: vec![
            SavedCalculation {
                column: seeded.name_column.id,
                calculation: Calculation::Count,
            },
            SavedCalculation {
                column: seeded.plus_ones_column.id,
                calculation: Calculation::Sum,
            },
        ],
    }
}

fn view_op(seeded: &Seeded, view: ViewId, change: ViewChange) -> Vec<DatabaseOp> {
    vec![DatabaseOp::View {
        table: seeded.table_id,
        view,
        change,
    }]
}

async fn apply(seeded: &Seeded, ops: Vec<DatabaseOp>) -> Result<Vec<OpResult>, DatabaseError> {
    let version = table_version(&seeded.world, seeded.table_id);
    seeded
        .service
        .apply_ops(
            edit(seeded.database_id),
            viewer(OWNER),
            OpBatch {
                ops,
                base_versions: HashMap::from([(seeded.table_id, version)]),
            },
        )
        .await
}

/// A `Guests` table view with [`guest_display`].
async fn guests_view(seeded: &Seeded) -> ViewId {
    let id = ViewId::generate();
    apply(
        seeded,
        view_op(
            seeded,
            id,
            ViewChange::Create {
                view: NewView {
                    name: "Guests".into(),
                    query: ViewQuery::default(),
                    layout: RequestedLayout::Table { columns: vec![] },
                    display: Some(guest_display(seeded)),
                },
            },
        ),
    )
    .await
    .unwrap();
    id
}

fn stored(seeded: &Seeded, view: ViewId) -> DatabaseView {
    seeded
        .world
        .lock()
        .unwrap()
        .views
        .iter()
        .find(|stored| stored.id == view)
        .cloned()
        .unwrap()
}

#[tokio::test]
async fn a_layout_only_update_keeps_the_display_settings() {
    let seeded = seeded().await;
    let view = guests_view(&seeded).await;

    // What the old editor sends on a width, order or wrap change.
    let widened = RequestedLayout::Table {
        columns: vec![ViewColumn {
            column: seeded.name_column.id,
            width: Some(240),
            wrap: None,
        }],
    };
    apply(
        &seeded,
        view_op(
            &seeded,
            view,
            ViewChange::Update {
                name: None,
                query: None,
                layout: Some(widened),
                display: None,
            },
        ),
    )
    .await
    .unwrap();

    let after = stored(&seeded, view);
    assert_eq!(after.display, Some(guest_display(&seeded)));
    assert!(matches!(after.layout, ViewLayout::Table { ref columns } if columns.len() == 1));
}

#[tokio::test]
async fn a_display_update_replaces_the_settings_whole() {
    let seeded = seeded().await;
    let view = guests_view(&seeded).await;
    let tall = ViewDisplay {
        row_height: RowHeight::Tall,
        ..ViewDisplay::default()
    };

    apply(
        &seeded,
        view_op(
            &seeded,
            view,
            ViewChange::Update {
                name: None,
                query: None,
                layout: None,
                display: Some(tall.clone()),
            },
        ),
    )
    .await
    .unwrap();

    assert_eq!(stored(&seeded, view).display, Some(tall));
}

#[tokio::test]
async fn display_settings_naming_another_tables_column_are_refused() {
    let seeded = seeded().await;
    let view = guests_view(&seeded).await;
    let elsewhere = ColumnId::generate();

    let error = apply(
        &seeded,
        view_op(
            &seeded,
            view,
            ViewChange::Update {
                name: None,
                query: None,
                layout: None,
                display: Some(ViewDisplay {
                    hidden_columns: vec![elsewhere],
                    ..ViewDisplay::default()
                }),
            },
        ),
    )
    .await
    .unwrap_err();

    let DatabaseError::InvalidOp(refusal) = error else {
        panic!("expected a refused op, got {error:?}");
    };
    assert_eq!(
        refusal.reason,
        format!("no column {elsewhere} in this table")
    );
    assert_eq!(stored(&seeded, view).display, Some(guest_display(&seeded)));
}

#[tokio::test]
async fn deleting_a_column_unhides_it_and_drops_its_calculation() {
    let seeded = seeded().await;
    let view = guests_view(&seeded).await;

    for column in [seeded.status_column.id, seeded.plus_ones_column.id] {
        apply(
            &seeded,
            vec![DatabaseOp::Column {
                table: seeded.table_id,
                column,
                change: ColumnChange::Delete,
            }],
        )
        .await
        .unwrap();
    }

    assert_eq!(
        stored(&seeded, view).display,
        Some(ViewDisplay {
            hidden_columns: vec![],
            calculations: vec![SavedCalculation {
                column: seeded.name_column.id,
                calculation: Calculation::Count,
            }],
            ..guest_display(&seeded)
        })
    );
}

#[tokio::test]
async fn a_duplicate_copies_the_display_settings_onto_the_copys_columns() {
    let seeded = seeded().await;
    let view = guests_view(&seeded).await;

    let copy = seeded
        .service
        .duplicate_database(
            receipt::<ViewAccessLevel>(seeded.database_id, VIEWER, AccessLevel::View),
            user(VIEWER),
            None,
            None,
        )
        .await
        .unwrap();

    let w = seeded.world.lock().unwrap();
    let copied = w
        .views
        .iter()
        .find(|stored| stored.database_id == copy.id && stored.name == "Guests")
        .unwrap();
    assert_ne!(copied.id, view);
    let copy_column = |source: ColumnId| {
        let definition = w
            .columns
            .iter()
            .find(|column| column.id == source)
            .unwrap()
            .property_definition_id;
        let name = w.definitions[&definition].definition.display_name.clone();
        w.columns
            .iter()
            .find(|column| {
                column.table_id == copied.table_id
                    && w.definitions[&column.property_definition_id]
                        .definition
                        .display_name
                        == name
            })
            .unwrap()
            .id
    };
    let expected = ViewDisplay {
        hidden_columns: vec![copy_column(seeded.status_column.id)],
        calculations: vec![
            SavedCalculation {
                column: copy_column(seeded.name_column.id),
                calculation: Calculation::Count,
            },
            SavedCalculation {
                column: copy_column(seeded.plus_ones_column.id),
                calculation: Calculation::Sum,
            },
        ],
        ..guest_display(&seeded)
    };
    assert_ne!(expected.hidden_columns, vec![seeded.status_column.id]);
    assert_eq!(copied.display, Some(expected));
}

#[tokio::test]
async fn undoing_a_display_update_brings_back_the_old_settings() {
    let seeded = seeded().await;
    let view = guests_view(&seeded).await;
    let applied = seeded
        .service
        .apply_ops_with_changes(
            edit(seeded.database_id),
            viewer(OWNER),
            view_op(
                &seeded,
                view,
                ViewChange::Update {
                    name: None,
                    query: None,
                    layout: None,
                    display: Some(ViewDisplay::default()),
                },
            )
            .into(),
        )
        .await
        .unwrap();
    let [change] = applied.changes.as_slice() else {
        panic!("one table changed: {:?}", applied.changes);
    };

    seeded
        .service
        .undo_change(edit(seeded.database_id), viewer(OWNER), change.change)
        .await
        .unwrap();

    assert_eq!(stored(&seeded, view).display, Some(guest_display(&seeded)));
}
