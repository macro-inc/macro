//! Postgres integration tests for cross-database row search: title substring
//! search, empty-query recency, LIKE escaping, limit bounds, direct/form grants,
//! stranger isolation, and trashed databases.

use databases_types::{CellValue, CellWrite, DatabaseOp, OpResult, RowsChange, RowsResult};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use uuid::Uuid;

use super::apply_ops::{edit, guests, insert_named_user, service, viewer};
use crate::pg_databases_repo::PgDatabasesRepo;
use databases_core::models::{DatabaseRowSearchHit, DatabaseRowSearchRequest, RowId, Viewer};
use databases_core::ports::{DatabaseRowSearchService, DatabasesRepo, DatabasesService};
use properties_outbound::properties_pg_repo::PropertiesPgRepo;

fn user_viewer(id: &str) -> Viewer {
    Viewer {
        user_id: MacroUserIdStr::parse_from_str(id).unwrap().into_owned(),
        acting_bot: None,
    }
}

async fn search(
    pool: &PgPool,
    who: &Viewer,
    query: &str,
    limit: Option<u16>,
) -> Vec<DatabaseRowSearchHit> {
    service(pool)
        .search_rows(who, DatabaseRowSearchRequest::new(query, limit))
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn owner_editor_viewer_search_rows_and_stranger_or_trashed_db_never_leak(pool: PgPool) {
    let guests = guests(&pool).await;
    let svc = service(&pool);

    // Give the database a custom appearance so search hits carry it.
    let appearance = entity_kind::EntityAppearance {
        icon: Some(entity_kind::AppearanceIcon::Emoji {
            value: "🚀".into()
        }),
        color: Some(entity_kind::AppearanceColor::Blue),
    };
    svc.set_appearance(edit(guests.database_id), appearance.clone())
        .await
        .unwrap();

    let created = svc
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            vec![DatabaseOp::Rows {
                table: guests.table_id,
                change: RowsChange::Insert {
                    rows: vec![
                        vec![CellWrite {
                            column: guests.name,
                            value: CellValue::Text("Launch Roadmap".into()),
                        }],
                        vec![CellWrite {
                            column: guests.name,
                            value: CellValue::Text("100% Launch_Check\\Final".into()),
                        }],
                        vec![CellWrite {
                            column: guests.name,
                            value: CellValue::Text("Quiet Note".into()),
                        }],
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
            change: RowsResult::Inserted { rows: inserted },
            ..
        },
    ] = created.as_slice()
    else {
        panic!("expected inserted rows, got {created:?}");
    };
    let (roadmap, special, quiet): (RowId, RowId, RowId) = (inserted[0], inserted[1], inserted[2]);

    // Give deterministic updated_at ordering for recency test.
    sqlx::query!(
        "UPDATE database_rows SET updated_at = '2026-12-01T10:00:00Z' WHERE id = $1",
        roadmap.into_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE database_rows SET updated_at = '2026-12-02T10:00:00Z' WHERE id = $1",
        special.into_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE database_rows SET updated_at = '2026-12-03T10:00:00Z' WHERE id = $1",
        quiet.into_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();

    // Empty query returns recent rows ordered by updated_at DESC, carrying appearance.
    let recent = search(&pool, &viewer(), "", Some(2)).await;
    assert_eq!(
        recent.iter().map(|hit| hit.row_id).collect::<Vec<_>>(),
        vec![quiet, special]
    );
    assert_eq!(recent[0].database_name, "Offsite");
    assert_eq!(recent[0].table_name, "Table 1");
    assert_eq!(recent[0].title.as_deref(), Some("Quiet Note"));
    assert_eq!(recent[0].database_appearance, Some(appearance.clone()));

    // Case-insensitive substring search matches both "launch" rows, newest first.
    let launch = search(&pool, &viewer(), "lAuNcH", Some(10)).await;
    assert_eq!(
        launch.iter().map(|hit| hit.row_id).collect::<Vec<_>>(),
        vec![special, roadmap]
    );

    // LIKE metacharacters (`%`, `_`, `\`) match literally and never act as wildcards.
    let percent_hits = search(&pool, &viewer(), "100%", Some(10)).await;
    assert_eq!(
        percent_hits
            .iter()
            .map(|hit| hit.row_id)
            .collect::<Vec<_>>(),
        vec![special]
    );
    let underscore_hits = search(&pool, &viewer(), "Launch_Check", Some(10)).await;
    assert_eq!(
        underscore_hits
            .iter()
            .map(|hit| hit.row_id)
            .collect::<Vec<_>>(),
        vec![special]
    );
    let backslash_hits = search(&pool, &viewer(), r"Check\Final", Some(10)).await;
    assert_eq!(
        backslash_hits
            .iter()
            .map(|hit| hit.row_id)
            .collect::<Vec<_>>(),
        vec![special]
    );
    assert_eq!(search(&pool, &viewer(), "%", Some(10)).await.len(), 1);
    assert_eq!(search(&pool, &viewer(), "_", Some(10)).await.len(), 1);

    // A viewer granted direct access on the database can search its rows.
    let reader_id = "macro|search-reader@example.com";
    insert_named_user(&pool, reader_id).await;
    let reader = user_viewer(reader_id);
    assert_eq!(search(&pool, &reader, "", Some(10)).await, vec![]);
    assert_eq!(search(&pool, &reader, "launch", Some(10)).await, vec![]);

    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'database', $2, 'user', 'view')
        "#,
        guests.database_id.into_uuid(),
        reader_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(search(&pool, &reader, "roadmap", Some(10)).await.len(), 1);

    // A stranger with no grant sees nothing.
    let stranger_id = "macro|search-stranger@example.com";
    insert_named_user(&pool, stranger_id).await;
    let stranger = user_viewer(stranger_id);
    assert_eq!(search(&pool, &stranger, "", Some(10)).await, vec![]);
    assert_eq!(search(&pool, &stranger, "launch", Some(10)).await, vec![]);

    // A live form with responses_visible grants view access; hidden responses do not.
    let form_viewer_id = "macro|search-form-viewer@example.com";
    insert_named_user(&pool, form_viewer_id).await;
    let form_viewer = user_viewer(form_viewer_id);
    let form_id = Uuid::now_v7();
    let owner = viewer();
    sqlx::query!(
        r#"
        INSERT INTO forms (id, database_id, table_id, owner_id, name, responses_visible)
        VALUES ($1, $2, $3, $4, 'RSVP', false)
        "#,
        form_id,
        guests.database_id.into_uuid(),
        guests.table_id.into_uuid(),
        owner.user_id.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'form', $2, 'user', 'view')
        "#,
        form_id,
        form_viewer_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        search(&pool, &form_viewer, "roadmap", Some(10)).await,
        vec![]
    );

    sqlx::query!(
        "UPDATE forms SET responses_visible = true WHERE id = $1",
        form_id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        search(&pool, &form_viewer, "roadmap", Some(10)).await.len(),
        1
    );

    // Trashing the database hides all its rows from both recent and title search.
    PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()))
        .trash_database(guests.database_id, chrono::Utc::now())
        .await
        .unwrap();
    assert_eq!(search(&pool, &viewer(), "", Some(10)).await, vec![]);
    assert_eq!(search(&pool, &viewer(), "launch", Some(10)).await, vec![]);
    assert_eq!(search(&pool, &reader, "roadmap", Some(10)).await, vec![]);
    assert_eq!(
        search(&pool, &form_viewer, "roadmap", Some(10)).await,
        vec![]
    );
}
