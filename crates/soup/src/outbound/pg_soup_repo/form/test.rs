use super::*;
use crate::outbound::pg_soup_repo::database::test::{PLANNING, drive_of, page_ids, viewer};
use crate::outbound::pg_soup_repo::expanded::dynamic::{
    ExpandedDynamicCursorArgs, expanded_dynamic_cursor_soup,
};
use filter_ast::Expr;
use item_filters::ast::form::FormLiteral;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use models_pagination::{Identify, Query, SimpleSortMethod};

const ROADMAP: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000001);
const INTAKE: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000004);
const INTAKE_TABLE: Uuid = Uuid::from_u128(0x7ab10000_0000_0000_0000_000000000004);
const FEATURE_REQUESTS: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000001);
const INTAKE_FORM: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000004);
const LUNCH_POLL: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000005);
const OLD_FORM: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000006);
const OPEN_CALL: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000007);
const FEEDBACK: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000008);

async fn forms(
    pool: &PgPool,
    user_id: MacroUserIdStr<'static>,
    filter: Expr<FormLiteral>,
) -> Vec<Uuid> {
    page_ids(
        pool,
        user_id,
        SimpleSortMethod::UpdatedAt,
        drive_of(None, Some(filter)),
    )
    .await
}

fn include() -> Expr<FormLiteral> {
    Expr::val(FormLiteral::Include)
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_viewer_lists_the_forms_they_hold_a_grant_on(pool: PgPool) {
    let items = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(),
            limit: 20,
            cursor: Query::Sort(
                SimpleSortMethod::UpdatedAt.into(),
                drive_of(None, Some(include())),
            ),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap();

    assert_eq!(
        items.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![FEEDBACK, INTAKE_FORM, FEATURE_REQUESTS],
        "the poll, the trashed form and the public form with no grant stay out"
    );
    let SoupItem::Form(intake) = &items[1] else {
        panic!("expected a form, got {:?}", items[1]);
    };
    assert_eq!(
        intake,
        &SoupForm {
            id: INTAKE_FORM,
            name: "Intake form".into(),
            description: String::new(),
            appearance: None,
            owner_id: Owner::from_principal_str("macro|stranger@drive.test").unwrap(),
            database_id: INTAKE,
            table_id: INTAKE_TABLE,
            status: FormStatus::Closed,
            audience: Audience::Public,
            is_hidden_in_drive: false,
            project_id: None,
            created_at: "2026-03-04T00:00:00Z".parse().unwrap(),
            updated_at: "2026-03-14T00:00:00Z".parse().unwrap(),
            trashed_at: None,
            extra: (),
        }
    );
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn forms_stay_out_of_queries_that_do_not_ask_for_them(pool: PgPool) {
    assert!(
        forms(&pool, viewer(), Expr::is_not(include()))
            .await
            .is_empty()
    );
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_poll_is_listed_only_when_the_filter_asks_for_hidden_forms(pool: PgPool) {
    assert_eq!(
        forms(&pool, viewer(), Expr::val(FormLiteral::HiddenInDrive(true))).await,
        vec![LUNCH_POLL]
    );
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn trashed_forms_are_listed_only_when_the_filter_asks_for_them(pool: PgPool) {
    assert_eq!(
        forms(&pool, viewer(), Expr::val(FormLiteral::Trashed(true))).await,
        vec![OLD_FORM]
    );
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_folder_lists_the_forms_filed_in_it(pool: PgPool) {
    assert_eq!(
        forms(&pool, viewer(), Expr::val(FormLiteral::ProjectId(PLANNING))).await,
        vec![FEATURE_REQUESTS]
    );
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn owned_and_shared_forms_split_on_the_owner(pool: PgPool) {
    let owner = Expr::val(FormLiteral::Owner(
        Owner::from_principal_str("macro|viewer@drive.test").unwrap(),
    ));
    assert_eq!(
        forms(&pool, viewer(), owner.clone()).await,
        vec![FEATURE_REQUESTS]
    );
    assert_eq!(
        forms(&pool, viewer(), Expr::and(include(), Expr::is_not(owner))).await,
        vec![FEEDBACK, INTAKE_FORM]
    );
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_public_form_without_a_grant_is_not_listed_even_by_id(pool: PgPool) {
    assert!(
        forms(&pool, viewer(), Expr::val(FormLiteral::Id(OPEN_CALL)))
            .await
            .is_empty()
    );
    // Named ids check access per candidate; they must admit exactly what the
    // listing does.
    let listed = forms(&pool, viewer(), include()).await;
    let every_id = [
        FEATURE_REQUESTS,
        INTAKE_FORM,
        LUNCH_POLL,
        OLD_FORM,
        OPEN_CALL,
        FEEDBACK,
    ]
    .into_iter()
    .map(|id| Expr::val(FormLiteral::Id(id)))
    .reduce(Expr::or)
    .unwrap();
    assert_eq!(forms(&pool, viewer(), every_id).await, listed);
    for id in &listed {
        assert_eq!(
            forms(&pool, viewer(), Expr::val(FormLiteral::Id(*id))).await,
            vec![*id]
        );
    }
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn hydrating_by_id_keeps_the_grant_and_trash_rules(pool: PgPool) {
    let entities = [FEATURE_REQUESTS, LUNCH_POLL, OLD_FORM, OPEN_CALL]
        .map(|id| EntityType::Form.with_entity_string(id.to_string()));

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
        vec![LUNCH_POLL, FEATURE_REQUESTS]
    );
    let SoupItem::Form(requests) = &items[1] else {
        panic!("expected a form");
    };
    assert_eq!(requests.database_id, ROADMAP);
    assert_eq!(requests.project_id, Some(PLANNING));
    assert_eq!(requests.description, "Ask for things");
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn detail_joins_accept_mixed_soup_ids(pool: PgPool) {
    for detail in [
        include_str!("../expanded/dynamic/form_detail.sql"),
        include_str!("../expanded/dynamic/form_grouped_detail.sql"),
    ] {
        let query = format!(
            "WITH TopItems(item_type, id, sort_ts, sort_key, group_key, group_order, group_total_count, row_in_group) AS (
                VALUES
                    ('chat', 'legacy-chat-id', now(), 0::double precision, 'group', NULL::text, 3::bigint, 1::bigint),
                    ('database', 'f0000000-0000-0000-0000-000000000004', now(), 0, 'group', NULL, 3, 2),
                    ('form', 'f0000000-0000-0000-0000-000000000001', now(), 0, 'group', NULL, 3, 3)
            ), GroupedItems AS (SELECT * FROM TopItems), details AS ({detail})
            SELECT id FROM details"
        );
        let ids: Vec<String> = sqlx::query_scalar(&query).fetch_all(&pool).await.unwrap();
        assert_eq!(ids, vec![FEATURE_REQUESTS.to_string()]);
    }
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_form_named_by_its_database_lists_and_sorts_under_that_name(pool: PgPool) {
    sqlx::query!(
        "UPDATE forms SET name_follows_database = true WHERE id = $1",
        FEATURE_REQUESTS
    )
    .execute(&pool)
    .await
    .unwrap();

    let name_of = |items: &[SoupItem<()>]| {
        items
            .iter()
            .find_map(|item| match item {
                SoupItem::Form(form) if form.id == FEATURE_REQUESTS => Some(form.name.clone()),
                _ => None,
            })
            .expect("the form is listed")
    };

    let sort =
        crate::domain::models::DynamicSort::name(crate::domain::models::SoupSortDirection::Asc);
    let listed = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(),
            limit: 20,
            cursor: Query::Sort(sort, drive_of(None, Some(include()))),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(name_of(&listed), "Roadmap");
    assert_eq!(
        listed.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![FEEDBACK, INTAKE_FORM, FEATURE_REQUESTS],
        "sorted as Roadmap, not by its stored name"
    );

    let hydrated = by_ids(
        &pool,
        AdvancedSortParams {
            user_id: viewer(),
            entities: &[EntityType::Form.with_entity_string(FEATURE_REQUESTS.to_string())],
        },
    )
    .await
    .unwrap();
    assert_eq!(name_of(&hydrated), "Roadmap");
}

#[sqlx::test(
    fixtures("../database/test/drive.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_forms_bin_pages_by_name_under_the_database_name_it_follows(pool: PgPool) {
    use crate::domain::models::{DynamicSort, SoupSortDirection};
    use crate::outbound::pg_soup_repo::expanded::dynamic::{
        GroupedDynamicCursorArgs, expanded_dynamic_cursor_soup_grouped,
    };
    use models_grouping::{GroupByField, GroupingConfig};
    use models_pagination::{CursorVal, CursorWithValAndFilter, SortOn};

    sqlx::query!(
        "UPDATE forms SET name_follows_database = true WHERE id = $1",
        FEATURE_REQUESTS
    )
    .execute(&pool)
    .await
    .unwrap();

    let named = || {
        drive_of(
            None,
            [FEATURE_REQUESTS, INTAKE_FORM, FEEDBACK]
                .into_iter()
                .map(|id| Expr::val(FormLiteral::Id(id)))
                .reduce(Expr::or),
        )
    };
    let sort = DynamicSort::name(SoupSortDirection::Asc);
    let mut cursor = Query::Sort(sort, named());
    let mut seen = Vec::new();
    for _ in 0..4 {
        let page = expanded_dynamic_cursor_soup_grouped(
            &pool,
            GroupedDynamicCursorArgs {
                user_id: viewer(),
                limit: 1,
                cursor,
                exclude_frecency: false,
                grouping: GroupingConfig {
                    field: GroupByField::EntityType,
                    group_key: Some("form".to_owned()),
                    per_group_limit: None,
                },
            },
        )
        .await
        .unwrap()
        .collect::<Vec<_>>();
        let Some(info) = page.first() else { break };
        assert_eq!(page.len(), 1);
        assert_eq!(info.index_in_group, seen.len() + 1);
        assert_eq!(info.total_group_count, 3);
        seen.push((info.item.id(), info.item.name().map(str::to_owned)));
        cursor = Query::Cursor(CursorWithValAndFilter {
            id: info.item.id(),
            limit: 1,
            val: CursorVal {
                sort_type: sort,
                last_val: sort.position(
                    None,
                    info.item.name(),
                    SoupItem::sort_on(SimpleSortMethod::UpdatedAt)(&info.item).last_val,
                ),
            },
            filter: named(),
        });
    }
    assert_eq!(
        seen,
        vec![
            (FEEDBACK, Some("Feedback".to_owned())),
            (INTAKE_FORM, Some("Intake form".to_owned())),
            (FEATURE_REQUESTS, Some("Roadmap".to_owned())),
        ]
    );
}
