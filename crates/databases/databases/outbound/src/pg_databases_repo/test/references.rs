//! What a project lists as Referenced by, read from real cells: the rows of
//! databases the viewer can read whose Projects cell names it.

use databases_types::{
    CellValue, CellWrite, ColumnChange, ColumnId, ColumnKind, DatabaseOp, EntityKind, EntityRef,
    NewColumn, OpResult, RowChanges, RowsChange, RowsResult,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;

use super::apply_ops::{edit, guests, insert_named_user, service, viewer};
use crate::pg_databases_repo::PgDatabasesRepo;
use databases_core::models::{ReferencingRow, RowId, Viewer};
use databases_core::ports::{DatabaseReferenceReads, DatabasesRepo, DatabasesService};
use properties::outbound::properties_pg_repo::PropertiesPgRepo;

const SPRING: &str = "0192c1a0-0000-7000-8000-000000000001";
const AUTUMN: &str = "0192c1a0-0000-7000-8000-000000000002";

fn project(id: &str) -> CellValue {
    CellValue::Entities(vec![EntityRef {
        entity_type: EntityKind::Initiative,
        entity_id: id.into(),
    }])
}

async fn referencing(pool: &PgPool, viewer: &Viewer, id: &str) -> Vec<ReferencingRow> {
    service(pool)
        .rows_referencing(viewer, EntityKind::Initiative, &[id.to_string()])
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_project_lists_the_rows_whose_projects_cell_names_it(pool: PgPool) {
    let guests = guests(&pool).await;
    let service = service(&pool);
    let projects = ColumnId::generate();
    let created = service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            vec![
                DatabaseOp::Column {
                    table: guests.table_id,
                    column: projects,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Project".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Initiative,
                                multi: false,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Rows {
                    table: guests.table_id,
                    change: RowsChange::Insert {
                        rows: vec![
                            vec![
                                CellWrite {
                                    column: guests.name,
                                    value: CellValue::Text("Lookbook shoot".into()),
                                },
                                CellWrite {
                                    column: projects,
                                    value: project(SPRING),
                                },
                            ],
                            vec![CellWrite {
                                column: guests.name,
                                value: CellValue::Text("Studio booking".into()),
                            }],
                        ],
                        ids: None,
                    },
                },
            ]
            .into(),
        )
        .await
        .unwrap();
    let [
        _,
        OpResult::Rows {
            change: RowsResult::Inserted { rows: inserted },
            ..
        },
    ] = created.as_slice()
    else {
        panic!("expected a column and two rows, got {created:?}");
    };
    let (shoot, booking): (RowId, RowId) = (inserted[0], inserted[1]);

    assert_eq!(
        referencing(&pool, &viewer(), SPRING).await,
        vec![ReferencingRow {
            referenced_id: SPRING.into(),
            row_id: shoot,
            table_id: guests.table_id,
            database_id: guests.database_id,
            database_name: "Offsite".into(),
            title: Some("Lookbook shoot".into()),
        }]
    );
    assert_eq!(referencing(&pool, &viewer(), AUTUMN).await, vec![]);

    // Picking a project for the second row and moving the first to another.
    let update = |rows: RowChanges| DatabaseOp::Rows {
        table: guests.table_id,
        change: RowsChange::Update { changes: rows },
    };
    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            vec![
                update(RowChanges::Uniform {
                    rows: vec![booking],
                    cells: vec![CellWrite {
                        column: projects,
                        value: project(SPRING),
                    }],
                }),
                update(RowChanges::Uniform {
                    rows: vec![shoot],
                    cells: vec![CellWrite {
                        column: projects,
                        value: project(AUTUMN),
                    }],
                }),
            ]
            .into(),
        )
        .await
        .unwrap();
    let rows_of = |rows: Vec<ReferencingRow>| rows.into_iter().map(|row| row.row_id).collect();
    let spring: Vec<RowId> = rows_of(referencing(&pool, &viewer(), SPRING).await);
    let autumn: Vec<RowId> = rows_of(referencing(&pool, &viewer(), AUTUMN).await);
    assert_eq!((spring, autumn), (vec![booking], vec![shoot]));

    // Clearing the cell takes the row off the project.
    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            vec![update(RowChanges::Uniform {
                rows: vec![booking],
                cells: vec![CellWrite {
                    column: projects,
                    value: CellValue::Clear,
                }],
            })]
            .into(),
        )
        .await
        .unwrap();
    assert_eq!(referencing(&pool, &viewer(), SPRING).await, vec![]);

    // Someone the database is not shared with sees none of its rows.
    let outsider = "macro|references-outsider@macro.com";
    insert_named_user(&pool, outsider).await;
    let outsider = Viewer {
        user_id: MacroUserIdStr::parse_from_str(outsider)
            .unwrap()
            .into_owned(),
        acting_bot: None,
    };
    assert_eq!(referencing(&pool, &outsider, AUTUMN).await, vec![]);
    assert_eq!(referencing(&pool, &viewer(), AUTUMN).await.len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_untitled_row_is_listed_until_its_database_is_trashed(pool: PgPool) {
    let guests = guests(&pool).await;
    let service = service(&pool);
    let projects = ColumnId::generate();
    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            vec![
                DatabaseOp::Column {
                    table: guests.table_id,
                    column: projects,
                    change: ColumnChange::Create {
                        definition: NewColumn::New {
                            name: "Project".into(),
                            kind: ColumnKind::Entity {
                                target: EntityKind::Initiative,
                                multi: false,
                            },
                            options: Vec::new(),
                            infer_type: false,
                        },
                        after: None,
                    },
                },
                DatabaseOp::Rows {
                    table: guests.table_id,
                    change: RowsChange::Insert {
                        rows: vec![vec![CellWrite {
                            column: projects,
                            value: project(SPRING),
                        }]],
                        ids: None,
                    },
                },
            ]
            .into(),
        )
        .await
        .unwrap();
    let listed = referencing(&pool, &viewer(), SPRING).await;
    assert_eq!(listed.len(), 1);
    // An empty title column leaves the row untitled.
    assert_eq!(listed[0].title, None);

    PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()))
        .trash_database(guests.database_id, chrono::Utc::now())
        .await
        .unwrap();
    assert_eq!(referencing(&pool, &viewer(), SPRING).await, vec![]);
}
