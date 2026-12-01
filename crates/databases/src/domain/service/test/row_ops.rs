//! A host's row-only batch writes rows and refuses every structure op.

use super::*;
use crate::domain::ports::DatabaseRowWrites;

/// The receipt a host that decided access itself writes with.
fn internal(database_id: DatabaseId) -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::dangerously_assert_internal_user(
        &database_id.to_string(),
        EntityType::Database,
    )
}

#[tokio::test]
async fn row_inserts_updates_and_deletes_apply_together() {
    let seeded = seeded().await;
    let doomed = insert_names(&seeded, &["Ana"]).await[0];
    let added = RowId::new();

    let applied = seeded
        .service
        .apply_row_ops(
            internal(seeded.database_id),
            viewer(VIEWER),
            OpBatch::from(vec![
                DatabaseOp::Rows {
                    table: seeded.table_id,
                    change: RowsChange::Insert {
                        rows: vec![vec![CellWrite {
                            column: seeded.name_column.id,
                            value: CellValue::Text("Bo".into()),
                        }]],
                        ids: Some(vec![added]),
                    },
                },
                DatabaseOp::Rows {
                    table: seeded.table_id,
                    change: RowsChange::Update {
                        changes: RowChanges::Uniform {
                            rows: vec![seeded.row_id],
                            cells: vec![CellWrite {
                                column: seeded.name_column.id,
                                value: CellValue::Text("Samuel".into()),
                            }],
                        },
                    },
                },
                DatabaseOp::Rows {
                    table: seeded.table_id,
                    change: RowsChange::Delete { rows: vec![doomed] },
                },
            ]),
        )
        .await
        .expect("row ops apply under an internal receipt");

    assert_eq!(applied.results.len(), 3);
    assert!(!applied.changes.is_empty());
    assert_eq!(
        row_ids(&seeded.world, seeded.table_id),
        vec![seeded.row_id, added]
    );
    assert_eq!(
        cell(
            &seeded.world,
            seeded.row_id,
            seeded.name_column.property_definition_id
        ),
        Some(PropertyValue::Str("Samuel".into()))
    );
}

/// Each structure op refuses the batch, the row op beside it included, and
/// names the op; an option added for a select column is structure too.
#[tokio::test]
async fn every_structure_op_refuses_the_whole_batch() {
    let seeded = seeded().await;
    let structure = [
        DatabaseOp::Column {
            table: seeded.table_id,
            column: seeded.status_column.id,
            change: ColumnChange::AddOptions {
                options: vec![NewOption {
                    id: OptionId::new(),
                    label: "Maybe".into(),
                }],
            },
        },
        DatabaseOp::Column {
            table: seeded.table_id,
            column: ColumnId::new(),
            change: ColumnChange::Create {
                definition: NewColumn::New {
                    name: "Notes".into(),
                    kind: ColumnKind::Text,
                    options: vec![],
                    infer_type: false,
                },
                after: None,
            },
        },
        DatabaseOp::Column {
            table: seeded.table_id,
            column: seeded.plus_ones_column.id,
            change: ColumnChange::Delete,
        },
        DatabaseOp::Table {
            table: TableId::new(),
            change: TableChange::Create {
                name: "Sessions".into(),
            },
        },
        DatabaseOp::Table {
            table: seeded.table_id,
            change: TableChange::Rename {
                name: "Attendees".into(),
                previous_name: None,
            },
        },
        DatabaseOp::ReorderTables {
            order: vec![seeded.table_id],
        },
    ];
    let batches_before = seeded.world.lock().unwrap().write_batches;

    for op in structure {
        let error = seeded
            .service
            .apply_row_ops(
                internal(seeded.database_id),
                viewer(VIEWER),
                OpBatch::from(vec![
                    DatabaseOp::Rows {
                        table: seeded.table_id,
                        change: RowsChange::Delete {
                            rows: vec![seeded.row_id],
                        },
                    },
                    op.clone(),
                ]),
            )
            .await
            .expect_err("structure is not a row change");

        let DatabaseError::InvalidOp(refusal) = error else {
            panic!("{op:?}: expected a refused op, got {error:?}");
        };
        assert_eq!(refusal.op, 1, "{op:?}");
        assert_eq!(
            seeded.world.lock().unwrap().write_batches,
            batches_before,
            "{op:?}"
        );
    }
}
