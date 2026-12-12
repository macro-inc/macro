//! Storage reads of named rows across several tables: only the rows each read
//! names that belong to its table, with its table's columns, even when two
//! reads name one table.

use databases_types::{CellValue, CellWrite, DatabaseOp, RowsChange};
use properties_types::service::property_value::PropertyValue;
use uuid::Uuid;

use super::apply_ops::{edit, guests, service, viewer};
use super::*;
use databases_core::models::{CreateDatabase, DatabaseId, TableId};
use databases_core::ports::{DatabasesRepo, DatabasesService};
use databases_core::storage::{DatabaseStorageService, StorageRowsRead};

fn row(n: u128) -> RowId {
    RowId::from_uuid(Uuid::from_u128(
        0x0196_0000_0000_7000_8000_0000_0000_0000 + n,
    ))
}

async fn insert_named(
    pool: &PgPool,
    database: DatabaseId,
    table: TableId,
    column: databases_core::models::ColumnId,
    rows: &[(RowId, &str)],
) {
    service(pool)
        .apply_ops(
            edit(database),
            viewer(),
            vec![DatabaseOp::Rows {
                table,
                change: RowsChange::Insert {
                    rows: rows
                        .iter()
                        .map(|(_, name)| {
                            vec![CellWrite {
                                column,
                                value: CellValue::Text((*name).into()),
                            }]
                        })
                        .collect(),
                    ids: Some(rows.iter().map(|(id, _)| *id).collect()),
                },
            }]
            .into(),
        )
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn named_rows_are_read_only_from_the_table_each_read_names(pool: PgPool) {
    let guests = guests(&pool).await;
    let repo = PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()));
    let elsewhere = service(&pool)
        .create_database(CreateDatabase {
            name: "Elsewhere".into(),
            owner_id: viewer().user_id,
            acting_bot: None,
            first_table: None,
        })
        .await
        .unwrap();
    let elsewhere_table = repo.get_database(elsewhere.id).await.unwrap().unwrap().1[0].id;
    let elsewhere_name = repo.columns_for_tables(&[elsewhere_table]).await.unwrap()[0].id;
    let (sam, alex, kim, robin, missing) = (row(1), row(2), row(3), row(4), row(5));
    insert_named(
        &pool,
        guests.database_id,
        guests.table_id,
        guests.name,
        &[(sam, "Sam"), (alex, "Alex"), (kim, "Kim")],
    )
    .await;
    insert_named(
        &pool,
        elsewhere.id,
        elsewhere_table,
        elsewhere_name,
        &[(robin, "Robin")],
    )
    .await;

    let refs = repo
        .rows_in_tables(&[guests.table_id], &[kim, sam, robin, missing])
        .await
        .unwrap();
    assert_eq!(
        refs.iter()
            .map(|(table, row)| (*table, row.id))
            .collect::<Vec<_>>(),
        vec![(guests.table_id, sam), (guests.table_id, kim)],
        "only the named rows of the named tables, in position order"
    );

    let read = service(&pool)
        .storage_tables_rows(
            &[
                StorageRowsRead {
                    database: guests.database_id,
                    table: guests.table_id,
                    rows: vec![kim, robin, sam, missing],
                },
                StorageRowsRead {
                    database: guests.database_id,
                    table: elsewhere_table,
                    rows: vec![robin],
                },
                StorageRowsRead {
                    database: elsewhere.id,
                    table: elsewhere_table,
                    rows: vec![robin, alex],
                },
                StorageRowsRead {
                    database: guests.database_id,
                    table: guests.table_id,
                    rows: vec![alex],
                },
            ],
            None,
        )
        .await
        .unwrap();

    assert_eq!(read.len(), 3, "a table outside its resource is left out");
    assert_eq!(read[0].table, guests.table_id);
    assert_eq!(
        read[0]
            .columns
            .iter()
            .map(|column| (column.column.id, column.sql_name.as_str()))
            .collect::<Vec<_>>(),
        vec![(guests.name, "\"Name\""), (guests.status, "\"Status\"")]
    );
    assert_eq!(
        read[0]
            .rows
            .iter()
            .map(|row| (row.row_id, row.cells.get(&guests.name).cloned()))
            .collect::<Vec<_>>(),
        vec![
            (sam, Some(PropertyValue::Str("Sam".into()))),
            (kim, Some(PropertyValue::Str("Kim".into()))),
        ]
    );
    assert_eq!(read[1].table, elsewhere_table);
    assert_eq!(
        read[1]
            .rows
            .iter()
            .map(|row| (row.row_id, row.cells.get(&elsewhere_name).cloned()))
            .collect::<Vec<_>>(),
        vec![(robin, Some(PropertyValue::Str("Robin".into())))]
    );
    assert_eq!(read[2].table, guests.table_id);
    assert_eq!(
        read[2]
            .rows
            .iter()
            .map(|row| row.row_id)
            .collect::<Vec<_>>(),
        vec![alex],
        "a second read of the same table gets only its own rows"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn generic_database_entity_column_sorts_by_entity_id_with_empty_last(pool: PgPool) {
    use databases_core::models::{ColumnId, OpBatch};
    use databases_core::storage::StorageRowsQuery;
    use databases_types::views::{SortDirection, SortKey, ViewQuery};
    use databases_types::{ColumnChange, ColumnKind, EntityKind, EntityRef, NewColumn};

    let guests = guests(&pool).await;
    let service = service(&pool);
    let repo = PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()));

    let people = ColumnId::generate();
    let docs = ColumnId::generate();
    let tasks = ColumnId::generate();
    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            OpBatch::from(vec![
                DatabaseOp::Column {
                    table: guests.table_id,
                    column: people,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Owner".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::User,
                                multi: false,
                            },
                            options: vec![],
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: guests.table_id,
                    column: docs,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Doc".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Document,
                                multi: false,
                            },
                            options: vec![],
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Column {
                    table: guests.table_id,
                    column: tasks,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Task".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Task,
                                multi: false,
                            },
                            options: vec![],
                            infer_type: false,
                        },
                        after: None,
                    },
                },
            ]),
        )
        .await
        .unwrap();

    let (r_high, r_empty, r_low, r_mid) = (row(10), row(11), row(12), row(13));
    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            OpBatch::from(vec![DatabaseOp::Rows {
                table: guests.table_id,
                change: RowsChange::Insert {
                    ids: Some(vec![r_high, r_empty, r_low, r_mid]),
                    rows: vec![
                        vec![
                            CellWrite {
                                column: people,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::User,
                                    entity_id: "macro|zoe@example.com".into(),
                                }]),
                            },
                            CellWrite {
                                column: docs,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::Document,
                                    entity_id: "01900000-0000-7000-8000-0000000000cc".into(),
                                }]),
                            },
                            CellWrite {
                                column: tasks,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::Task,
                                    entity_id: "01900000-0000-7000-8000-000000000033".into(),
                                }]),
                            },
                        ],
                        vec![],
                        vec![
                            CellWrite {
                                column: people,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::User,
                                    entity_id: "macro|ada@example.com".into(),
                                }]),
                            },
                            CellWrite {
                                column: docs,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::Document,
                                    entity_id: "01900000-0000-7000-8000-0000000000aa".into(),
                                }]),
                            },
                            CellWrite {
                                column: tasks,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::Task,
                                    entity_id: "01900000-0000-7000-8000-000000000011".into(),
                                }]),
                            },
                        ],
                        vec![
                            CellWrite {
                                column: people,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::User,
                                    entity_id: "macro|max@example.com".into(),
                                }]),
                            },
                            CellWrite {
                                column: docs,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::Document,
                                    entity_id: "01900000-0000-7000-8000-0000000000bb".into(),
                                }]),
                            },
                            CellWrite {
                                column: tasks,
                                value: CellValue::Entities(vec![EntityRef {
                                    entity_type: EntityKind::Task,
                                    entity_id: "01900000-0000-7000-8000-000000000022".into(),
                                }]),
                            },
                        ],
                    ],
                },
            }]),
        )
        .await
        .unwrap();

    #[cfg(feature = "view_rows")]
    let (query_table, catalog, table_version, view_reader) = {
        use crate::pg_view_rows::PgViewRows;
        use database_sql_engine::catalog::{
            Catalog, Column as QueryColumn, ColumnKind as QueryColumnKind, Table as QueryTable,
            TableSource,
        };
        let columns = repo.columns_for_tables(&[guests.table_id]).await.unwrap();
        let table_version = repo
            .get_database(guests.database_id)
            .await
            .unwrap()
            .unwrap()
            .1[0]
            .version;
        let query_table = QueryTable {
            id: guests.table_id,
            database_id: guests.database_id,
            database: "Offsite".into(),
            name: "Guests".into(),
            source: TableSource::Database,
            columns: columns
                .iter()
                .filter_map(|col| {
                    let def = col.property_definition_id;
                    let (name, kind) = if col.id == people {
                        (
                            "Owner",
                            QueryColumnKind::Entity {
                                target: EntityKind::User.into(),
                                multi: false,
                            },
                        )
                    } else if col.id == docs {
                        (
                            "Doc",
                            QueryColumnKind::Entity {
                                target: EntityKind::Document.into(),
                                multi: false,
                            },
                        )
                    } else if col.id == tasks {
                        (
                            "Task",
                            QueryColumnKind::Entity {
                                target: EntityKind::Task.into(),
                                multi: false,
                            },
                        )
                    } else {
                        return None;
                    };
                    Some(QueryColumn {
                        id: def.into(),
                        placement: col.id,
                        name: name.into(),
                        kind,
                        formula: None,
                        read_only: false,
                    })
                })
                .collect(),
        };
        let catalog = Catalog {
            tables: vec![query_table.clone()],
            scope: None,
        };
        (
            query_table,
            catalog,
            table_version,
            PgViewRows::new(pool.clone()),
        )
    };

    for col in [people, docs, tasks] {
        let asc_query = ViewQuery {
            filter: None,
            sort: vec![SortKey {
                column: col,
                direction: SortDirection::Ascending,
            }],
        };
        let storage_asc = service
            .storage_rows(
                guests.database_id,
                guests.table_id,
                StorageRowsQuery {
                    after: None,
                    query: asc_query.clone(),
                    row_ids: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(
            storage_asc
                .rows
                .iter()
                .map(|r| r.row_id)
                .collect::<Vec<_>>(),
            vec![r_low, r_mid, r_high, r_empty]
        );
        #[cfg(feature = "view_rows")]
        {
            use databases_core::view_rows::ViewRowsRepository;
            let compiled_asc =
                database_sql_engine::compile_table_query(guests.table_id, &asc_query, &catalog)
                    .unwrap();
            let view_asc = view_reader
                .page(
                    &query_table,
                    &compiled_asc,
                    table_version,
                    None,
                    50,
                    &databases_core::view_rows::ViewRowsContext::default(),
                )
                .await
                .unwrap();
            assert_eq!(view_asc, vec![r_low, r_mid, r_high, r_empty]);
        }

        let desc_query = ViewQuery {
            filter: None,
            sort: vec![SortKey {
                column: col,
                direction: SortDirection::Descending,
            }],
        };
        let storage_desc = service
            .storage_rows(
                guests.database_id,
                guests.table_id,
                StorageRowsQuery {
                    after: None,
                    query: desc_query.clone(),
                    row_ids: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(
            storage_desc
                .rows
                .iter()
                .map(|r| r.row_id)
                .collect::<Vec<_>>(),
            vec![r_high, r_mid, r_low, r_empty]
        );
        #[cfg(feature = "view_rows")]
        {
            use databases_core::view_rows::ViewRowsRepository;
            let compiled_desc =
                database_sql_engine::compile_table_query(guests.table_id, &desc_query, &catalog)
                    .unwrap();
            let view_desc = view_reader
                .page(
                    &query_table,
                    &compiled_desc,
                    table_version,
                    None,
                    50,
                    &databases_core::view_rows::ViewRowsContext::default(),
                )
                .await
                .unwrap();
            assert_eq!(view_desc, vec![r_high, r_mid, r_low, r_empty]);
        }
    }
}
