//! A cell may not newly reference a CRM company or person the writer can't
//! see, as an entity property may not; what it already held, and what an
//! undo puts back, stay.

use super::*;
use crate::journal::UndoOutcome;
use crate::models::ChangeId;
use databases_types::{EntityKind, EntityRef, RowChange};

const SEEN: &str = "0192c1a0-0000-7000-8000-0000000000a1";
const HIDDEN: &str = "0192c1a0-0000-7000-8000-0000000000a2";
const HIDDEN_PERSON: &str = "0192c1a0-0000-7000-8000-0000000000a3";

fn records(kind: EntityKind, ids: &[&str]) -> CellValue {
    CellValue::Entities(
        ids.iter()
            .map(|id| EntityRef {
                entity_type: kind,
                entity_id: (*id).into(),
            })
            .collect(),
    )
}

fn hide(seeded: &Seeded, ids: &[&str]) {
    seeded.world.lock().unwrap().hidden_crm_records =
        ids.iter().map(|id| Uuid::parse_str(id).unwrap()).collect();
}

fn refusal(result: Result<Vec<OpResult>, DatabaseError>) -> String {
    match result {
        Err(DatabaseError::InvalidOp(refusal)) => refusal.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn last_check(seeded: &Seeded) -> (Vec<Uuid>, Vec<Uuid>) {
    seeded
        .world
        .lock()
        .unwrap()
        .crm_reference_checks
        .last()
        .cloned()
        .unwrap()
}

async fn apply(seeded: &Seeded, ops: Vec<DatabaseOp>) -> Result<Vec<OpResult>, DatabaseError> {
    seeded
        .service
        .apply_ops(edit(seeded.database_id), viewer(OWNER), ops.into())
        .await
}

/// Gives the guest list `Account` (a company) and `Contact` (a person)
/// columns.
async fn with_crm_columns(seeded: &Seeded) -> (ColumnId, ColumnId) {
    let (account, contact) = (ColumnId::generate(), ColumnId::generate());
    let column = |column, name: &str, target| DatabaseOp::Column {
        table: seeded.table_id,
        column,
        change: ColumnChange::Create {
            definition: NewColumn::New {
                name: name.into(),
                kind: ColumnKind::Entity {
                    target,
                    multi: true,
                },
                options: vec![],
                infer_type: false,
            },
            after: None,
        },
    };
    apply(
        seeded,
        vec![
            column(account, "Account", EntityKind::Company),
            column(contact, "Contact", EntityKind::Contact),
        ],
    )
    .await
    .unwrap();
    (account, contact)
}

fn insert(seeded: &Seeded, column: ColumnId, value: CellValue) -> Vec<DatabaseOp> {
    vec![DatabaseOp::Rows {
        table: seeded.table_id,
        change: RowsChange::Insert {
            rows: vec![vec![
                CellWrite {
                    column: seeded.name_column.id,
                    value: CellValue::Text("Alex".into()),
                },
                CellWrite { column, value },
            ]],
            ids: None,
        },
    }]
}

fn set(seeded: &Seeded, row: RowId, column: ColumnId, value: CellValue) -> Vec<DatabaseOp> {
    vec![DatabaseOp::Rows {
        table: seeded.table_id,
        change: RowsChange::Update {
            changes: RowChanges::PerRow {
                rows: vec![RowChange {
                    row,
                    cells: vec![CellWrite { column, value }],
                }],
            },
        },
    }]
}

#[tokio::test]
async fn a_new_row_may_not_reference_a_crm_record_the_writer_cannot_see() {
    let seeded = seeded().await;
    let (account, contact) = with_crm_columns(&seeded).await;
    hide(&seeded, &[HIDDEN, HIDDEN_PERSON]);
    let rows = row_ids(&seeded.world, seeded.table_id).len();

    for (column, value) in [
        (account, records(EntityKind::Company, &[SEEN, HIDDEN])),
        (contact, records(EntityKind::Contact, &[HIDDEN_PERSON])),
    ] {
        assert_eq!(
            refusal(apply(&seeded, insert(&seeded, column, value)).await),
            "a referenced company or person is not accessible"
        );
    }
    assert_eq!(row_ids(&seeded.world, seeded.table_id).len(), rows);

    apply(
        &seeded,
        insert(&seeded, account, records(EntityKind::Company, &[SEEN])),
    )
    .await
    .unwrap();
    assert_eq!(row_ids(&seeded.world, seeded.table_id).len(), rows + 1);
}

#[tokio::test]
async fn a_cell_keeps_a_hidden_reference_it_already_held() {
    let seeded = seeded().await;
    let (account, _) = with_crm_columns(&seeded).await;
    apply(
        &seeded,
        set(
            &seeded,
            seeded.row_id,
            account,
            records(EntityKind::Company, &[HIDDEN]),
        ),
    )
    .await
    .unwrap();
    // The company turned private to a teammate after Sam's row named it.
    hide(&seeded, &[HIDDEN]);

    apply(
        &seeded,
        set(
            &seeded,
            seeded.row_id,
            account,
            records(EntityKind::Company, &[HIDDEN, SEEN]),
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        last_check(&seeded),
        (vec![Uuid::parse_str(SEEN).unwrap()], vec![]),
        "only the reference the write adds is checked"
    );

    let alex = {
        apply(
            &seeded,
            insert(&seeded, account, records(EntityKind::Company, &[SEEN])),
        )
        .await
        .unwrap();
        *row_ids(&seeded.world, seeded.table_id).last().unwrap()
    };
    assert_eq!(
        refusal(
            apply(
                &seeded,
                set(
                    &seeded,
                    alex,
                    account,
                    records(EntityKind::Company, &[HIDDEN])
                ),
            )
            .await
        ),
        "a referenced company or person is not accessible"
    );
}

async fn change(seeded: &Seeded, ops: Vec<DatabaseOp>) -> ChangeId {
    let applied = seeded
        .service
        .apply_ops_with_changes(edit(seeded.database_id), viewer(OWNER), ops.into())
        .await
        .unwrap();
    applied.changes[0].change
}

async fn undo(seeded: &Seeded, change: ChangeId) -> UndoOutcome {
    seeded
        .service
        .undo_change(edit(seeded.database_id), viewer(OWNER), change)
        .await
        .unwrap()
}

#[tokio::test]
async fn an_undo_puts_back_a_hidden_reference_the_change_removed() {
    let seeded = seeded().await;
    let (account, _) = with_crm_columns(&seeded).await;
    apply(
        &seeded,
        set(
            &seeded,
            seeded.row_id,
            account,
            records(EntityKind::Company, &[HIDDEN]),
        ),
    )
    .await
    .unwrap();
    let cleared = change(
        &seeded,
        set(
            &seeded,
            seeded.row_id,
            account,
            records(EntityKind::Company, &[SEEN]),
        ),
    )
    .await;
    let deleted = change(
        &seeded,
        vec![DatabaseOp::Rows {
            table: seeded.table_id,
            change: RowsChange::Delete {
                rows: vec![seeded.row_id],
            },
        }],
    )
    .await;
    hide(&seeded, &[HIDDEN]);

    for change in [deleted, cleared] {
        let outcome = undo(&seeded, change).await;
        assert!(
            matches!(outcome, UndoOutcome::Reverted { .. }),
            "{outcome:?}"
        );
    }

    let definition = seeded
        .world
        .lock()
        .unwrap()
        .columns
        .iter()
        .find(|column| column.id == account)
        .unwrap()
        .property_definition_id;
    let Some(PropertyValue::EntityRef(references)) = cell(&seeded.world, seeded.row_id, definition)
    else {
        panic!("Sam's row names no company");
    };
    assert_eq!(
        references
            .iter()
            .map(|reference| reference.entity_id.as_str())
            .collect::<Vec<_>>(),
        vec![HIDDEN]
    );
}
