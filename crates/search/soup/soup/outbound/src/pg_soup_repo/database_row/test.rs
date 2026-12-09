use super::*;
use crate::pg_soup_repo::expanded::dynamic::{
    ExpandedDynamicCursorArgs, GroupedDynamicCursorArgs, expanded_dynamic_cursor_soup,
    expanded_dynamic_cursor_soup_grouped,
};
use filter_ast::Expr;
use grouping_types::{GroupByField, GroupingConfig};
use item_filters::ast::{
    EntityFilterAst,
    calendar_event::CalendarEventLiteral,
    chat::ChatLiteral,
    database_row::DatabaseRowLiteral,
    document::DocumentLiteral,
    project::ProjectLiteral,
    properties::{PropertiesLiteral, PropertyMatchValue},
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::{
    Cursor, CursorVal, CursorWithValAndFilter, Identify, Query, SimpleSortMethod,
};
use properties_types::service::property_value::PropertyValue;
use soup_core::models::sort::DynamicSortValue;
use soup_core::models::{DynamicSort, SoupSortDirection};
use soup_types::database_row::SoupDatabaseRow;
use std::sync::Arc;

const CRM: Uuid = Uuid::from_u128(0xdb000000_0000_0000_0000_000000000001);
const DEALS: Uuid = Uuid::from_u128(0x7ab00000_0000_0000_0000_000000000001);
const CONTACTS: Uuid = Uuid::from_u128(0x7ab00000_0000_0000_0000_000000000002);
const NOTES: Uuid = Uuid::from_u128(0x7ab00000_0000_0000_0000_000000000003);
const STAGE: Uuid = Uuid::from_u128(0x5e1ec700_0000_0000_0000_000000000001);
const WON: Uuid = Uuid::from_u128(0x0e000000_0000_0000_0000_000000000001);
const LOST: Uuid = Uuid::from_u128(0x0e000000_0000_0000_0000_000000000002);
const DEAL_1: Uuid = Uuid::from_u128(0x70000000_0000_0000_0000_000000000001);
const DEAL_2: Uuid = Uuid::from_u128(0x70000000_0000_0000_0000_000000000002);
const DEAL_3: Uuid = Uuid::from_u128(0x70000000_0000_0000_0000_000000000003);
const NOTE: Uuid = Uuid::from_u128(0x70000000_0000_0000_0000_000000000005);

fn viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|viewer@databases.test").unwrap()
}

fn stranger() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|stranger@databases.test").unwrap()
}

/// Rows only: every other kind the dynamic query reads is ruled out the way
/// the browser rules it out.
fn rows_of(row_filter: Option<Expr<DatabaseRowLiteral>>) -> EntityFilterAst {
    EntityFilterAst {
        database_row_filter: row_filter.map(Arc::new),
        database_filter: None,
        form_filter: None,
        document_filter: Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil())))),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::Importance(false)))),
        project_filter: Some(Arc::new(Expr::val(ProjectLiteral::Importance(false)))),
        calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil())))),
        ..EntityFilterAst::default()
    }
}

async fn page(
    pool: &PgPool,
    user_id: MacroUserIdStr<'static>,
    filter: EntityFilterAst,
) -> Vec<SoupItem<()>> {
    expanded_dynamic_cursor_soup(
        pool,
        ExpandedDynamicCursorArgs {
            user_id,
            limit: 20,
            cursor: Query::Sort(SimpleSortMethod::CreatedAt.into(), filter),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap()
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_viewer_reads_the_won_deals_of_one_table(pool: PgPool) {
    let items = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: MacroUserIdStr::parse_from_str("macro|viewer@databases.test").unwrap(),
            limit: 20,
            cursor: Query::Sort(
                SimpleSortMethod::CreatedAt.into(),
                EntityFilterAst {
                    database_row_filter: Some(Arc::new(Expr::val(DatabaseRowLiteral::TableId(
                        DEALS,
                    )))),
                    document_filter: Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil())))),
                    chat_filter: Some(Arc::new(Expr::val(ChatLiteral::Importance(false)))),
                    project_filter: Some(Arc::new(Expr::val(ProjectLiteral::Importance(false)))),
                    calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(
                        Uuid::nil(),
                    )))),
                    properties_filter: Some(Arc::new(Expr::val(PropertiesLiteral {
                        property_definition_id: STAGE,
                        entity_type: None,
                        value: PropertyMatchValue::SelectOption(WON),
                    }))),
                    ..EntityFilterAst::default()
                },
            ),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap();

    let rows: Vec<SoupDatabaseRow> = items
        .into_iter()
        .map(|item| match item {
            SoupItem::DatabaseRow(row) => row,
            other => panic!("expected a database row, got {other:?}"),
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            SoupDatabaseRow {
                id: DEAL_3,
                table_id: DEALS,
                database_id: CRM,
                title: Some("Won".into()),
                table_name: Some("Deals".into()),
                database_name: Some("CRM".into()),
                database_appearance: None,
                position: "c".into(),
                owner_id: Owner::from_principal_str("macro|owner@databases.test").unwrap(),
                created_by: None,
                created_at: "2026-01-03T00:00:00Z".parse().unwrap(),
                updated_at: "2026-01-05T00:00:00Z".parse().unwrap(),
                extra: (),
            },
            SoupDatabaseRow {
                id: DEAL_1,
                table_id: DEALS,
                database_id: CRM,
                title: Some("Won".into()),
                table_name: Some("Deals".into()),
                database_name: Some("CRM".into()),
                database_appearance: None,
                position: "a".into(),
                owner_id: Owner::from_principal_str("macro|owner@databases.test").unwrap(),
                created_by: Some("macro|owner@databases.test".into()),
                created_at: "2026-01-01T00:00:00Z".parse().unwrap(),
                updated_at: "2026-01-01T00:00:00Z".parse().unwrap(),
                extra: (),
            },
        ]
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn naming_a_table_reads_only_that_tables_rows(pool: PgPool) {
    let items = page(
        &pool,
        viewer(),
        rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(DEALS)))),
    )
    .await;

    assert_eq!(
        items.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![DEAL_3, DEAL_2, DEAL_1]
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn rows_stay_out_of_queries_that_name_no_table(pool: PgPool) {
    assert!(page(&pool, viewer(), rows_of(None)).await.is_empty());
    assert!(
        page(
            &pool,
            viewer(),
            rows_of(Some(Expr::is_not(Expr::val(DatabaseRowLiteral::Include))))
        )
        .await
        .is_empty()
    );
    assert!(
        page(
            &pool,
            viewer(),
            rows_of(Some(Expr::is_not(Expr::val(DatabaseRowLiteral::TableId(
                CONTACTS
            ))))),
        )
        .await
        .is_empty()
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn include_reads_all_accessible_tables_but_not_private_rows(pool: PgPool) {
    let include = Some(Expr::val(DatabaseRowLiteral::Include));
    assert_eq!(
        page(&pool, viewer(), rows_of(include.clone()))
            .await
            .iter()
            .map(Identify::id)
            .collect::<Vec<_>>(),
        vec![
            Uuid::from_u128(0x70000000_0000_0000_0000_000000000004),
            DEAL_3,
            DEAL_2,
            DEAL_1,
        ]
    );
    assert_eq!(
        page(&pool, stranger(), rows_of(include))
            .await
            .iter()
            .map(Identify::id)
            .collect::<Vec<_>>(),
        vec![NOTE]
    );
    assert_eq!(
        page(
            &pool,
            viewer(),
            rows_of(Some(Expr::and(
                Expr::val(DatabaseRowLiteral::Include),
                Expr::is_not(Expr::val(DatabaseRowLiteral::TableId(CONTACTS))),
            ))),
        )
        .await
        .iter()
        .map(Identify::id)
        .collect::<Vec<_>>(),
        vec![DEAL_3, DEAL_2, DEAL_1]
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stranger_reads_no_rows_of_a_database_not_shared_with_them(pool: PgPool) {
    assert!(
        page(
            &pool,
            stranger(),
            rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(DEALS)))),
        )
        .await
        .is_empty()
    );
    assert_eq!(
        page(
            &pool,
            stranger(),
            rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(NOTES)))),
        )
        .await
        .iter()
        .map(Identify::id)
        .collect::<Vec<_>>(),
        vec![NOTE]
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn deals_grouped_by_stage_count_each_option(pool: PgPool) {
    let groups = expanded_dynamic_cursor_soup_grouped(
        &pool,
        GroupedDynamicCursorArgs {
            user_id: viewer(),
            limit: 20,
            cursor: Query::Sort(
                SimpleSortMethod::CreatedAt.into(),
                rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(DEALS)))),
            ),
            exclude_frecency: false,
            grouping: GroupingConfig {
                field: GroupByField::Property {
                    property_definition_id: STAGE,
                    entity_type: Some("DATABASE_ROW".into()),
                    bucketing: None,
                },
                group_key: None,
                per_group_limit: None,
            },
        },
    )
    .await
    .unwrap()
    .map(|info| (info.key, info.total_group_count, info.item.id()))
    .collect::<Vec<_>>();

    assert_eq!(
        groups,
        vec![
            (WON.to_string(), 2, DEAL_3),
            (WON.to_string(), 2, DEAL_1),
            (LOST.to_string(), 1, DEAL_2),
        ]
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn hydrating_by_id_keeps_the_database_access_rule(pool: PgPool) {
    let entities =
        [DEAL_1, NOTE].map(|id| EntityType::DatabaseRow.with_entity_string(id.to_string()));

    let items = by_ids(
        &pool,
        AdvancedSortParams {
            user_id: viewer(),
            entities: &entities,
        },
    )
    .await
    .unwrap();

    assert_eq!(
        items.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![DEAL_1]
    );
}

/// A row's cells are properties of database-owned definitions, which are
/// neither system properties nor the viewer's tags: a row carries them all.
#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_carries_every_cell_as_a_property(pool: PgPool) {
    let items = page(
        &pool,
        viewer(),
        rows_of(Some(Expr::val(DatabaseRowLiteral::Id(DEAL_1)))),
    )
    .await;

    let rows = crate::pg_soup_repo::populate_properties(&pool, viewer(), items)
        .await
        .unwrap();

    let [SoupItem::DatabaseRow(row)] = rows.as_slice() else {
        panic!("expected one database row, got {rows:?}");
    };
    let cells: Vec<(Uuid, Option<PropertyValue>)> = row
        .extra
        .properties
        .iter()
        .map(|property| (property.definition.id, property.value.clone()))
        .collect();
    assert_eq!(
        cells,
        vec![(STAGE, Some(PropertyValue::SelectOption(vec![WON])))]
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn detail_joins_accept_mixed_soup_ids(pool: PgPool) {
    for detail in [
        include_str!("../expanded/dynamic/database_row_detail.sql"),
        include_str!("../expanded/dynamic/database_row_grouped_detail.sql"),
    ] {
        // Exercise the production fragments; SQLx cannot expand include_str! inside SQL.
        let query = format!(
            "WITH TopItems(item_type, id, sort_ts, sort_key, group_key, group_order, group_total_count, row_in_group) AS (
                VALUES
                    ('chat', 'legacy-chat-id', now(), 0::double precision, 'group', NULL::text, 3::bigint, 1::bigint),
                    ('project', '70000000-0000-0000-0000-000000000001', now(), 0, 'group', NULL, 3, 2),
                    ('database_row', '70000000-0000-0000-0000-000000000003', now(), 0, 'group', NULL, 3, 3)
            ), GroupedItems AS (SELECT * FROM TopItems), details AS ({detail})
            SELECT id FROM details"
        );
        let ids: Vec<String> = sqlx::query_scalar(&query).fetch_all(&pool).await.unwrap();
        assert_eq!(ids, vec!["70000000-0000-0000-0000-000000000003"]);
    }
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn created_cursor_pages_equal_timestamps_without_skipping_rows(pool: PgPool) {
    sqlx::query!(
        "UPDATE database_rows SET created_at = '2026-01-03T00:00:00Z' WHERE table_id = $1",
        DEALS
    )
    .execute(&pool)
    .await
    .unwrap();
    let filter = rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(DEALS))));
    let first = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(),
            limit: 2,
            cursor: Query::Sort(SimpleSortMethod::CreatedAt.into(), filter.clone()),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        first.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![DEAL_3, DEAL_2]
    );

    let second = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(),
            limit: 2,
            cursor: Query::Cursor(Cursor {
                id: DEAL_2,
                limit: 2,
                val: CursorVal {
                    sort_type: SimpleSortMethod::CreatedAt.into(),
                    last_val: DynamicSortValue::Timestamp("2026-01-03T00:00:00Z".parse().unwrap()),
                },
                filter,
            }),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        second.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![DEAL_1]
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn core_rows_stay_out_of_soup_even_with_a_stray_database_grant(pool: PgPool) {
    let database = Uuid::now_v7();
    let table = Uuid::now_v7();
    let row = Uuid::now_v7();
    sqlx::query!("INSERT INTO databases (id) VALUES ($1)", database)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("INSERT INTO database_tables (id, database_id, name, position) VALUES ($1, $2, 'Contacts', '80')", table, database)
        .execute(&pool).await.unwrap();
    sqlx::query!(
        "INSERT INTO database_rows (id, table_id, position) VALUES ($1, $2, '80')",
        row,
        table
    )
    .execute(&pool)
    .await
    .unwrap();
    let user = viewer();
    sqlx::query!("INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'database', $2, 'user', 'owner')", database, user.as_ref())
        .execute(&pool).await.unwrap();
    assert!(
        page(
            &pool,
            viewer(),
            rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(table))))
        )
        .await
        .is_empty()
    );
    let entities = [EntityType::DatabaseRow.with_entity_string(row.to_string())];
    assert!(
        by_ids(
            &pool,
            AdvancedSortParams {
                user_id: viewer(),
                entities: &entities
            }
        )
        .await
        .unwrap()
        .is_empty()
    );
}

/// A form over the CRM's Deals table, granting the stranger `level`.
async fn grant_the_stranger_a_crm_form(
    pool: &PgPool,
    level: &str,
    trashed: bool,
    responses_visible: bool,
) {
    let form_id = Uuid::now_v7();
    let stranger = stranger();
    sqlx::query!(
        r#"
        INSERT INTO forms (id, name, owner_id, database_id, table_id, trashed_at, responses_visible)
        VALUES ($1, 'Deal intake', 'macro|owner@databases.test', $2, $3, CASE WHEN $4 THEN now() END, $5)
        "#,
        form_id,
        CRM,
        DEALS,
        trashed,
        responses_visible,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'form', $2, 'user', ($3::text)::"AccessLevel")
        "#,
        form_id,
        stranger.as_ref(),
        level,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// The stranger's rows over every table, in a page the filter does not pin
/// to one table.
async fn stranger_includes(pool: &PgPool) -> Vec<Uuid> {
    page(
        pool,
        stranger(),
        rows_of(Some(Expr::val(DatabaseRowLiteral::Include))),
    )
    .await
    .iter()
    .map(Identify::id)
    .collect()
}

async fn stranger_reads(pool: &PgPool) -> (Vec<Uuid>, Vec<Uuid>) {
    let listed = page(
        pool,
        stranger(),
        rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(DEALS)))),
    )
    .await
    .iter()
    .map(Identify::id)
    .collect();
    let entities =
        [DEAL_1, DEAL_2].map(|id| EntityType::DatabaseRow.with_entity_string(id.to_string()));
    let hydrated = by_ids(
        pool,
        AdvancedSortParams {
            user_id: stranger(),
            entities: &entities,
        },
    )
    .await
    .unwrap()
    .iter()
    .map(Identify::id)
    .collect();
    (listed, hydrated)
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_form_editor_reads_the_rows_of_the_forms_database(pool: PgPool) {
    grant_the_stranger_a_crm_form(&pool, "edit", false, false).await;

    assert_eq!(
        stranger_reads(&pool).await,
        (vec![DEAL_3, DEAL_2, DEAL_1], vec![DEAL_2, DEAL_1])
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_form_respondent_reads_no_rows(pool: PgPool) {
    grant_the_stranger_a_crm_form(&pool, "view", false, false).await;

    assert_eq!(stranger_reads(&pool).await, (Vec::new(), Vec::new()));
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_respondent_of_a_form_that_shares_responses_reads_its_rows(pool: PgPool) {
    grant_the_stranger_a_crm_form(&pool, "view", false, true).await;

    assert_eq!(
        stranger_reads(&pool).await,
        (vec![DEAL_3, DEAL_2, DEAL_1], vec![DEAL_2, DEAL_1])
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trashed_form_owner_reads_no_rows(pool: PgPool) {
    grant_the_stranger_a_crm_form(&pool, "owner", true, false).await;

    assert_eq!(stranger_reads(&pool).await, (Vec::new(), Vec::new()));
}

/// Rows have no name of their own, so a name-sorted page keeps every one of
/// them in the missing-name tail and still pages through it exactly once.
#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn unnamed_rows_page_through_the_missing_name_tail(pool: PgPool) {
    let sort = DynamicSort::name(SoupSortDirection::Asc);
    let mut cursor = Query::Sort(
        sort,
        rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(DEALS)))),
    );
    let mut seen = Vec::new();
    for _ in 0..3 {
        let page = expanded_dynamic_cursor_soup(
            &pool,
            ExpandedDynamicCursorArgs {
                user_id: viewer(),
                limit: 1,
                cursor,
                exclude_frecency: false,
            },
        )
        .await
        .unwrap();
        let Some(item) = page.first() else { break };
        seen.push(item.id());
        cursor = Query::Cursor(CursorWithValAndFilter {
            id: item.id(),
            limit: 1,
            val: CursorVal {
                sort_type: sort,
                last_val: sort.position(None, item.name(), item.updated_at()),
            },
            filter: rows_of(Some(Expr::val(DatabaseRowLiteral::TableId(DEALS)))),
        });
    }

    assert_eq!(seen, vec![DEAL_3, DEAL_2, DEAL_1]);
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn hydrating_rows_resolves_first_column_title_table_database_and_appearance(pool: PgPool) {
    let appearance = entity_kind::EntityAppearance {
        icon: Some(entity_kind::AppearanceIcon::Emoji {
            value: "🚀".into()
        }),
        color: Some(entity_kind::AppearanceColor::Blue),
    };
    let appearance_json = serde_json::to_value(&appearance).unwrap();
    sqlx::query!(
        "UPDATE database_entities SET appearance = $1 WHERE database_id = $2",
        appearance_json,
        CRM,
    )
    .execute(&pool)
    .await
    .unwrap();

    // Add a String title column ordered before Stage ('0' < 'a').
    let name_def = Uuid::now_v7();
    let name_col = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO property_definitions (id, display_name, data_type, is_multi_select, database_id)
         VALUES ($1, 'Name', 'STRING', false, $2)",
        name_def,
        CRM,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO database_columns (id, table_id, property_definition_id, position)
         VALUES ($1, $2, $3, '0')",
        name_col,
        DEALS,
        name_def,
    )
    .execute(&pool)
    .await
    .unwrap();

    let deal_1_title = serde_json::json!({"type": "String", "value": "  Acme Enterprise  "});
    let deal_2_blank = serde_json::json!({"type": "String", "value": "   "});
    sqlx::query!(
        "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
         VALUES ($1, $2, 'DATABASE_ROW', $3, $4), ($5, $6, 'DATABASE_ROW', $3, $7)",
        Uuid::now_v7(),
        DEAL_1.to_string(),
        name_def,
        deal_1_title,
        Uuid::now_v7(),
        DEAL_2.to_string(),
        deal_2_blank,
    )
    .execute(&pool)
    .await
    .unwrap();

    let entities =
        [DEAL_1, DEAL_2, NOTE].map(|id| EntityType::DatabaseRow.with_entity_string(id.to_string()));
    let hydrated = by_ids(
        &pool,
        AdvancedSortParams {
            user_id: viewer(),
            entities: &entities,
        },
    )
    .await
    .unwrap();
    let listed = page(
        &pool,
        viewer(),
        rows_of(Some(Expr::or(
            Expr::val(DatabaseRowLiteral::Id(DEAL_1)),
            Expr::val(DatabaseRowLiteral::Id(DEAL_2)),
        ))),
    )
    .await;

    for items in [hydrated, listed] {
        let rows: Vec<SoupDatabaseRow> = items
            .into_iter()
            .map(|item| match item {
                SoupItem::DatabaseRow(row) => row,
                other => panic!("expected a database row, got {other:?}"),
            })
            .collect();
        assert_eq!(rows.len(), 2);
        let deal_1 = rows.iter().find(|row| row.id == DEAL_1).unwrap();
        assert_eq!(deal_1.title.as_deref(), Some("Acme Enterprise"));
        assert_eq!(deal_1.table_name.as_deref(), Some("Deals"));
        assert_eq!(deal_1.database_name.as_deref(), Some("CRM"));
        assert_eq!(deal_1.database_appearance, Some(appearance.clone()));

        let deal_2 = rows.iter().find(|row| row.id == DEAL_2).unwrap();
        assert_eq!(deal_2.title, None);
        assert_eq!(deal_2.table_name.as_deref(), Some("Deals"));
        assert_eq!(deal_2.database_name.as_deref(), Some("CRM"));
        assert_eq!(deal_2.database_appearance, Some(appearance.clone()));
    }

    // Stranger cannot hydrate CRM rows by id or dynamic query.
    assert!(
        by_ids(
            &pool,
            AdvancedSortParams {
                user_id: stranger(),
                entities: &[EntityType::DatabaseRow.with_entity_string(DEAL_1.to_string())],
            },
        )
        .await
        .unwrap()
        .is_empty()
    );

    // Trashed database hides all rows even for viewers with a grant.
    sqlx::query!(
        "UPDATE database_entities SET trashed_at = now() WHERE database_id = $1",
        CRM,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        by_ids(
            &pool,
            AdvancedSortParams {
                user_id: viewer(),
                entities: &[EntityType::DatabaseRow.with_entity_string(DEAL_1.to_string())],
            },
        )
        .await
        .unwrap()
        .is_empty()
    );
    assert!(
        page(
            &pool,
            viewer(),
            rows_of(Some(Expr::val(DatabaseRowLiteral::Id(DEAL_1)))),
        )
        .await
        .is_empty()
    );
}

/// An artifact whose own database is the CRM, granting the stranger `level`
/// on the artifact, or, when `level` is `None`, shared only by a public link
/// at Edit.
async fn grant_the_stranger_a_crm_artifact(pool: &PgPool, level: Option<&str>, trashed: bool) {
    let document_id = Uuid::now_v7().to_string();
    sqlx::query!(
        r#"
        WITH document AS (
            INSERT INTO "Document" (id, name, owner, "fileType", "deletedAt")
            VALUES ($1, 'Pipeline board', 'macro|owner@databases.test', 'artifact', CASE WHEN $3 THEN now() END)
            RETURNING id
        )
        INSERT INTO artifacts (document_id, database_id) SELECT id, $2 FROM document
        "#,
        document_id,
        CRM,
        trashed,
    )
    .execute(pool)
    .await
    .unwrap();
    match level {
        Some(level) => {
            let stranger = stranger();
            sqlx::query!(
                r#"
                INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
                VALUES ($1::text::uuid, 'document', $2, 'user', ($3::text)::"AccessLevel")
                "#,
                document_id,
                stranger.as_ref(),
                level,
            )
            .execute(pool)
            .await
            .unwrap();
        }
        None => {
            sqlx::query!(
                r#"
                WITH share AS (
                    INSERT INTO "SharePermission" ("linkShare", "linkShareAccessLevel")
                    VALUES ('PUBLIC', 'edit')
                    RETURNING id
                )
                INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId")
                SELECT $1, id FROM share
                "#,
                document_id,
            )
            .execute(pool)
            .await
            .unwrap();
        }
    }
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn an_artifact_viewer_reads_the_rows_of_its_database(pool: PgPool) {
    grant_the_stranger_a_crm_artifact(&pool, Some("view"), false).await;

    assert_eq!(
        stranger_reads(&pool).await,
        (vec![DEAL_3, DEAL_2, DEAL_1], vec![DEAL_2, DEAL_1])
    );
    assert_eq!(
        stranger_includes(&pool).await,
        vec![
            NOTE,
            Uuid::from_u128(0x70000000_0000_0000_0000_000000000004),
            DEAL_3,
            DEAL_2,
            DEAL_1,
        ]
    );
    assert_eq!(
        page(
            &pool,
            stranger(),
            rows_of(Some(Expr::or(
                Expr::val(DatabaseRowLiteral::TableId(DEALS)),
                Expr::val(DatabaseRowLiteral::TableId(CONTACTS)),
            ))),
        )
        .await
        .iter()
        .map(Identify::id)
        .collect::<Vec<_>>(),
        vec![
            Uuid::from_u128(0x70000000_0000_0000_0000_000000000004),
            DEAL_3,
            DEAL_2,
            DEAL_1,
        ]
    );
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trashed_artifact_owner_reads_no_rows(pool: PgPool) {
    grant_the_stranger_a_crm_artifact(&pool, Some("owner"), true).await;

    assert_eq!(stranger_reads(&pool).await, (Vec::new(), Vec::new()));
    assert_eq!(stranger_includes(&pool).await, vec![NOTE]);
}

#[sqlx::test(fixtures("test/database_rows.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn an_artifact_link_reads_no_rows(pool: PgPool) {
    grant_the_stranger_a_crm_artifact(&pool, None, false).await;

    assert_eq!(stranger_reads(&pool).await, (Vec::new(), Vec::new()));
    assert_eq!(stranger_includes(&pool).await, vec![NOTE]);
}
