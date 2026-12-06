//! The existing SQL-backed journal fixture, shared with inverse replay.

use std::collections::{BTreeMap, HashMap};

use databases_types::{
    CellValue, CellWrite, ColumnChange, ColumnKind, DatabaseOp, NewColumn, NewOption, OpResult,
    OptionId, OptionRef, RowChange, RowChanges, RowsChange, RowsResult,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use sqlx::PgPool;
use {
    entity_access_core::models::AccessLevel, entity_access_core::models::EditAccessLevel,
    entity_access_core::models::Entity, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission, entity_access_core::models::EntityType,
};

use super::{insert_named_user, service};
use crate::pg_cell_store::PgCellStore;
use crate::pg_databases_repo::PgDatabasesRepo;
use databases_core::models::{ColumnId, CreateDatabase, DatabaseId, RowId, TableId, Viewer};
use databases_core::ports::{CellStore, DatabasesRepo, DatabasesService};

pub(crate) const WOLF: &str = "macro|wolf@macro.com";
pub(crate) const JULIA: &str = "macro|julia@macro.com";

pub(crate) fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

pub(crate) fn person(id: &str) -> Viewer {
    Viewer {
        user_id: user(id),
        acting_bot: None,
    }
}

pub(crate) fn edit_as(id: &str, database_id: DatabaseId) -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::try_new_authenticated_user(
        user(id),
        Entity {
            entity_id: database_id.to_string(),
            entity_type: EntityType::Database,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Edit,
        },
    )
    .unwrap()
}

/// Wolf's wedding database: `Guests(Name, RSVP[Yes, No, Maybe], Plus Ones)`,
/// its two columns added in one batch, the journal's first change.
pub(crate) struct Wedding {
    pub(crate) database_id: DatabaseId,
    pub(crate) table_id: TableId,
    pub(crate) name: ColumnId,
    pub(crate) rsvp: ColumnId,
    pub(crate) plus_ones: ColumnId,
    pub(crate) yes: OptionId,
    pub(crate) no: OptionId,
    pub(crate) maybe: OptionId,
}

pub(crate) async fn seed_wedding(pool: &PgPool) -> (Wedding, uuid::Uuid) {
    insert_named_user(pool, WOLF).await;
    insert_named_user(pool, JULIA).await;
    let service = service(pool);
    let database = service
        .create_database(CreateDatabase {
            name: "Wedding".into(),
            owner_id: user(WOLF),
            acting_bot: None,
            first_table: None,
        })
        .await
        .unwrap();
    let repo = PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()));
    let table_id = repo.get_database(database.id).await.unwrap().unwrap().1[0].id;
    let name = repo.columns_for_tables(&[table_id]).await.unwrap()[0].id;
    let (rsvp, plus_ones) = (ColumnId::generate(), ColumnId::generate());
    let (yes, no, maybe) = (
        OptionId::generate(),
        OptionId::generate(),
        OptionId::generate(),
    );
    service
        .apply_ops(
            edit_as(WOLF, database.id),
            person(WOLF),
            vec![
                DatabaseOp::Column {
                    table: table_id,
                    column: rsvp,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "RSVP".into(),
                            kind: ColumnKind::Select { multi: false },
                            options: vec![
                                NewOption {
                                    id: yes,
                                    label: "Yes".into(),
                                },
                                NewOption {
                                    id: no,
                                    label: "No".into(),
                                },
                                NewOption {
                                    id: maybe,
                                    label: "Maybe".into(),
                                },
                            ],
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: table_id,
                    column: plus_ones,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Plus Ones".into(),
                            kind: ColumnKind::Number,
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
            ]
            .into(),
        )
        .await
        .unwrap();
    let plus_ones_definition = repo
        .columns_for_tables(&[table_id])
        .await
        .unwrap()
        .into_iter()
        .find(|column| column.id == plus_ones)
        .unwrap()
        .property_definition_id;
    (
        Wedding {
            database_id: database.id,
            table_id,
            name,
            rsvp,
            plus_ones,
            yes,
            no,
            maybe,
        },
        plus_ones_definition,
    )
}

/// Step 1: Wolf inserts Maria (RSVP Yes, Plus Ones 1) and Omar (RSVP No).
pub(crate) async fn insert_guests(pool: &PgPool, wedding: &Wedding) -> (RowId, RowId) {
    let results = service(pool)
        .apply_ops(
            edit_as(WOLF, wedding.database_id),
            person(WOLF),
            vec![DatabaseOp::Rows {
                table: wedding.table_id,
                change: RowsChange::Insert {
                    rows: vec![
                        vec![
                            CellWrite {
                                column: wedding.name,
                                value: CellValue::Text("Maria".into()),
                            },
                            CellWrite {
                                column: wedding.rsvp,
                                value: CellValue::Options(vec![OptionRef::Id(wedding.yes)]),
                            },
                            CellWrite {
                                column: wedding.plus_ones,
                                value: CellValue::Number(1.0),
                            },
                        ],
                        vec![
                            CellWrite {
                                column: wedding.name,
                                value: CellValue::Text("Omar".into()),
                            },
                            CellWrite {
                                column: wedding.rsvp,
                                value: CellValue::Options(vec![OptionRef::Id(wedding.no)]),
                            },
                        ],
                    ],
                    ids: None,
                },
            }]
            .into(),
        )
        .await
        .unwrap();
    let [
        OpResult::Rows {
            change: RowsResult::Inserted { rows },
            ..
        },
    ] = results.as_slice()
    else {
        panic!("an insert answers its rows: {results:?}");
    };
    (rows[0], rows[1])
}

/// Step 2: Julia sets Maria's RSVP to Maybe.
pub(crate) async fn julia_says_maybe(pool: &PgPool, wedding: &Wedding, maria: RowId) {
    service(pool)
        .apply_ops(
            edit_as(JULIA, wedding.database_id),
            person(JULIA),
            vec![DatabaseOp::Rows {
                table: wedding.table_id,
                change: RowsChange::Update {
                    changes: RowChanges::PerRow {
                        rows: vec![RowChange {
                            row: maria,
                            cells: vec![CellWrite {
                                column: wedding.rsvp,
                                value: CellValue::Options(vec![OptionRef::Id(wedding.maybe)]),
                            }],
                        }],
                    },
                },
            }]
            .into(),
        )
        .await
        .unwrap();
}

/// Step 3: Julia deletes Omar.
pub(crate) async fn julia_deletes_omar(pool: &PgPool, wedding: &Wedding, omar: RowId) {
    service(pool)
        .apply_ops(
            edit_as(JULIA, wedding.database_id),
            person(JULIA),
            vec![DatabaseOp::Rows {
                table: wedding.table_id,
                change: RowsChange::Delete { rows: vec![omar] },
            }]
            .into(),
        )
        .await
        .unwrap();
}

/// Step 4: Wolf deletes the Plus Ones column.
pub(crate) async fn wolf_deletes_plus_ones(pool: &PgPool, wedding: &Wedding) {
    service(pool)
        .apply_ops(
            edit_as(WOLF, wedding.database_id),
            person(WOLF),
            vec![DatabaseOp::Column {
                table: wedding.table_id,
                column: wedding.plus_ones,
                change: ColumnChange::Delete,
            }]
            .into(),
        )
        .await
        .unwrap();
}

/// The table as a reader sees it: its columns in order, each with its
/// definition and name, and its rows in order with their cells.
#[derive(Debug, PartialEq)]
pub(crate) struct TableState {
    pub(crate) columns: Vec<(ColumnId, uuid::Uuid, Option<String>)>,
    pub(crate) rows: Vec<(RowId, String, BTreeMap<uuid::Uuid, serde_json::Value>)>,
}

pub(crate) async fn table_state(pool: &PgPool, table: TableId) -> TableState {
    let repo = PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()));
    let columns = repo
        .columns_for_tables(&[table])
        .await
        .unwrap()
        .into_iter()
        .map(|column| {
            (
                column.id,
                column.property_definition_id,
                column.display_name,
            )
        })
        .collect();
    let rows = repo.row_refs(table).await.unwrap();
    let ids: Vec<RowId> = rows.iter().map(|row| row.id).collect();
    let mut cells: HashMap<RowId, HashMap<uuid::Uuid, _>> =
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone()))
            .cells(&ids)
            .await
            .unwrap();
    TableState {
        columns,
        rows: rows
            .into_iter()
            .map(|row| {
                let cells = cells
                    .remove(&row.id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(definition, value)| (definition, serde_json::to_value(value).unwrap()))
                    .collect();
                (row.id, row.position.to_string(), cells)
            })
            .collect(),
    }
}
