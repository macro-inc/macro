use super::*;
use crate::domain::models::sort::DynamicSortValue;
use crate::outbound::pg_soup_repo::expanded::dynamic::{
    ExpandedDynamicCursorArgs, GroupedDynamicCursorArgs, expanded_dynamic_cursor_soup,
    expanded_dynamic_cursor_soup_grouped,
};
use filter_ast::Expr;
use item_filters::ast::{
    EntityFilterAst, calendar_event::CalendarEventLiteral, chat::ChatLiteral,
    database::DatabaseLiteral, document::DocumentLiteral, form::FormLiteral,
    project::ProjectLiteral, share_source::ShareSource,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::{AppearanceColor, AppearanceIcon, EntityAppearance};
use models_grouping::{GroupByField, GroupingConfig};
use models_pagination::{Cursor, CursorVal, Identify, Query, SimpleSortMethod};
use std::sync::Arc;

pub(in crate::outbound::pg_soup_repo) const PLANNING: Uuid =
    Uuid::from_u128(0xf0100000_0000_0000_0000_000000000001);
const ROADMAP: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000001);
const BUDGET: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000002);
const HIRING: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000003);
const INTAKE: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000004);
const LUNCH_POLL: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000005);
const OLD: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000006);
const SECRET: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000007);
const SURVEY: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000008);
const FEATURE_REQUESTS: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000001);
const INTAKE_FORM: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000004);
const FEEDBACK: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000008);

pub(in crate::outbound::pg_soup_repo) fn viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|viewer@drive.test").unwrap()
}

pub(in crate::outbound::pg_soup_repo) fn stranger() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|stranger@drive.test").unwrap()
}

/// Databases and forms only: every other kind the dynamic query reads is
/// ruled out the way the browser rules it out.
pub(in crate::outbound::pg_soup_repo) fn drive_of(
    databases: Option<Expr<DatabaseLiteral>>,
    forms: Option<Expr<FormLiteral>>,
) -> EntityFilterAst {
    EntityFilterAst {
        database_filter: databases.map(Arc::new),
        form_filter: forms.map(Arc::new),
        document_filter: Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil())))),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::Importance(false)))),
        project_filter: Some(Arc::new(Expr::val(ProjectLiteral::Importance(false)))),
        calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil())))),
        ..EntityFilterAst::default()
    }
}

pub(in crate::outbound::pg_soup_repo) async fn page_ids(
    pool: &PgPool,
    user_id: MacroUserIdStr<'static>,
    sort: SimpleSortMethod,
    filter: EntityFilterAst,
) -> Vec<Uuid> {
    expanded_dynamic_cursor_soup(
        pool,
        ExpandedDynamicCursorArgs {
            user_id,
            limit: 20,
            cursor: Query::Sort(sort.into(), filter),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap()
    .iter()
    .map(Identify::id)
    .collect()
}

async fn databases(
    pool: &PgPool,
    user_id: MacroUserIdStr<'static>,
    filter: Expr<DatabaseLiteral>,
) -> Vec<Uuid> {
    page_ids(
        pool,
        user_id,
        SimpleSortMethod::UpdatedAt,
        drive_of(Some(filter), None),
    )
    .await
}

fn include() -> Expr<DatabaseLiteral> {
    Expr::val(DatabaseLiteral::Include)
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_viewer_lists_owned_shared_team_and_form_reached_databases(pool: PgPool) {
    let items = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(),
            limit: 20,
            cursor: Query::Sort(
                SimpleSortMethod::UpdatedAt.into(),
                drive_of(Some(include()), None),
            ),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap();

    assert_eq!(
        items.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![INTAKE, HIRING, BUDGET, ROADMAP],
        "the poll's database, the trashed one, the private one and the one \
         behind a form the viewer only responds to stay out"
    );
    let SoupItem::Database(roadmap) = &items[3] else {
        panic!("expected a database, got {:?}", items[3]);
    };
    assert_eq!(
        roadmap,
        &SoupDatabase {
            id: ROADMAP,
            name: "Roadmap".into(),
            appearance: Some(EntityAppearance {
                icon: Some(AppearanceIcon::Emoji {
                    value: "🚀".into()
                }),
                color: Some(AppearanceColor::Blue),
            }),
            owner_id: Owner::from_principal_str("macro|viewer@drive.test").unwrap(),
            project_id: Some(PLANNING),
            is_hidden_in_drive: false,
            created_at: "2026-02-01T00:00:00Z".parse().unwrap(),
            updated_at: "2026-02-11T00:00:00Z".parse().unwrap(),
            trashed_at: None,
            extra: (),
        }
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn databases_stay_out_of_queries_that_do_not_ask_for_them(pool: PgPool) {
    assert!(
        page_ids(
            &pool,
            viewer(),
            SimpleSortMethod::UpdatedAt,
            drive_of(None, None)
        )
        .await
        .is_empty()
    );
    assert!(
        databases(&pool, viewer(), Expr::is_not(include()))
            .await
            .is_empty(),
        "a negated literal asks for nothing"
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stranger_lists_only_their_own_databases(pool: PgPool) {
    assert_eq!(
        databases(&pool, stranger(), include()).await,
        vec![SURVEY, SECRET, INTAKE]
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_polls_database_is_listed_only_when_the_filter_asks_for_hidden_ones(pool: PgPool) {
    let hidden = databases(
        &pool,
        viewer(),
        Expr::val(DatabaseLiteral::HiddenInDrive(true)),
    )
    .await;
    assert_eq!(hidden, vec![LUNCH_POLL]);

    let both = databases(
        &pool,
        viewer(),
        Expr::or(
            Expr::val(DatabaseLiteral::HiddenInDrive(true)),
            Expr::val(DatabaseLiteral::HiddenInDrive(false)),
        ),
    )
    .await;
    assert_eq!(both, vec![LUNCH_POLL, INTAKE, HIRING, BUDGET, ROADMAP]);
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn trashed_databases_are_listed_only_when_the_filter_asks_for_them(pool: PgPool) {
    let items = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(),
            limit: 20,
            cursor: Query::Sort(
                SimpleSortMethod::UpdatedAt.into(),
                drive_of(Some(Expr::val(DatabaseLiteral::Trashed(true))), None),
            ),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        items.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![OLD]
    );
    let SoupItem::Database(old) = &items[0] else {
        panic!("expected a database");
    };
    assert_eq!(
        old.trashed_at,
        Some("2026-02-20T00:00:00Z".parse().unwrap())
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_folder_lists_the_databases_filed_in_it(pool: PgPool) {
    assert_eq!(
        databases(
            &pool,
            viewer(),
            Expr::val(DatabaseLiteral::ProjectId(PLANNING))
        )
        .await,
        vec![ROADMAP]
    );
    assert_eq!(
        databases(
            &pool,
            viewer(),
            Expr::and(
                include(),
                Expr::is_not(Expr::val(DatabaseLiteral::ProjectId(PLANNING)))
            )
        )
        .await,
        vec![INTAKE, HIRING, BUDGET],
        "a database outside any folder is not in Planning"
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn owned_and_shared_split_on_the_owner(pool: PgPool) {
    let owner = Expr::val(DatabaseLiteral::Owner(
        Owner::from_principal_str("macro|viewer@drive.test").unwrap(),
    ));
    assert_eq!(
        databases(&pool, viewer(), owner.clone()).await,
        vec![ROADMAP]
    );
    assert_eq!(
        databases(&pool, viewer(), Expr::and(include(), Expr::is_not(owner))).await,
        vec![INTAKE, HIRING, BUDGET]
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn an_id_names_one_database_the_viewer_reaches(pool: PgPool) {
    // Named ids check access per candidate; they must admit exactly what the
    // listing does, through every route to a database.
    let listed = databases(&pool, viewer(), include()).await;
    for id in [ROADMAP, BUDGET, HIRING, INTAKE] {
        assert_eq!(
            databases(&pool, viewer(), Expr::val(DatabaseLiteral::Id(id))).await,
            vec![id]
        );
    }
    for id in [SECRET, SURVEY, LUNCH_POLL, OLD] {
        assert!(
            databases(&pool, viewer(), Expr::val(DatabaseLiteral::Id(id)))
                .await
                .is_empty(),
            "{id} stays out when named"
        );
    }
    let every_id = [
        ROADMAP, BUDGET, HIRING, INTAKE, SECRET, SURVEY, LUNCH_POLL, OLD,
    ]
    .into_iter()
    .map(|id| Expr::val(DatabaseLiteral::Id(id)))
    .reduce(Expr::or)
    .unwrap();
    assert_eq!(databases(&pool, viewer(), every_id).await, listed);
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn databases_sort_by_created_and_updated_time(pool: PgPool) {
    let filter = drive_of(Some(include()), None);
    assert_eq!(
        page_ids(&pool, viewer(), SimpleSortMethod::CreatedAt, filter.clone()).await,
        vec![INTAKE, HIRING, ROADMAP, BUDGET]
    );
    assert_eq!(
        page_ids(&pool, viewer(), SimpleSortMethod::UpdatedAt, filter).await,
        vec![INTAKE, HIRING, BUDGET, ROADMAP]
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn databases_page_by_updated_time_without_skipping(pool: PgPool) {
    let filter = drive_of(Some(include()), None);
    let first = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(),
            limit: 2,
            cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), filter.clone()),
            exclude_frecency: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        first.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![INTAKE, HIRING]
    );

    let second = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(),
            limit: 2,
            cursor: Query::Cursor(Cursor {
                id: HIRING,
                limit: 2,
                val: CursorVal {
                    sort_type: SimpleSortMethod::UpdatedAt.into(),
                    last_val: DynamicSortValue::Timestamp("2026-02-13T00:00:00Z".parse().unwrap()),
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
        vec![BUDGET, ROADMAP]
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn drive_lists_databases_and_forms_in_one_page(pool: PgPool) {
    assert_eq!(
        page_ids(
            &pool,
            viewer(),
            SimpleSortMethod::UpdatedAt,
            drive_of(Some(include()), Some(Expr::val(FormLiteral::Include))),
        )
        .await,
        vec![
            FEEDBACK,
            INTAKE_FORM,
            FEATURE_REQUESTS,
            INTAKE,
            HIRING,
            BUDGET,
            ROADMAP
        ]
    );
}

/// Drive's My files reads documents and folders beside databases and forms.
/// Their detail arms come first in the union and leave unused columns as bare
/// `NULL`, so the database and form arms must not give those columns a type.
#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn databases_and_forms_list_beside_documents_and_folders(pool: PgPool) {
    let filter = EntityFilterAst {
        database_filter: Some(Arc::new(include())),
        form_filter: Some(Arc::new(Expr::val(FormLiteral::Include))),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::Importance(false)))),
        calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil())))),
        ..EntityFilterAst::default()
    };

    let ids = page_ids(&pool, viewer(), SimpleSortMethod::UpdatedAt, filter).await;

    for id in [ROADMAP, FEEDBACK] {
        assert!(ids.contains(&id), "{id} missing from {ids:?}");
    }
}

/// A properties filter matching on a tag, or (`negated`) on its absence.
fn tag_filter(negated: bool) -> Arc<Expr<item_filters::ast::properties::PropertiesLiteral>> {
    let tag = Expr::val(item_filters::ast::properties::PropertiesLiteral {
        property_definition_id: Uuid::from_u128(9),
        entity_type: None,
        value: item_filters::ast::properties::PropertyMatchValue::SelectOption(Uuid::from_u128(10)),
    });
    Arc::new(if negated { Expr::is_not(tag) } else { tag })
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_properties_filter_keeps_databases_and_forms_only_when_propertyless_rows_match(
    pool: PgPool,
) {
    let drive = |negated| EntityFilterAst {
        properties_filter: Some(tag_filter(negated)),
        ..drive_of(Some(include()), Some(Expr::val(FormLiteral::Include)))
    };
    assert_eq!(
        page_ids(&pool, viewer(), SimpleSortMethod::UpdatedAt, drive(true)).await,
        vec![
            FEEDBACK,
            INTAKE_FORM,
            FEATURE_REQUESTS,
            INTAKE,
            HIRING,
            BUDGET,
            ROADMAP
        ],
        "databases and forms have no tags, so they lack this one"
    );
    assert!(
        page_ids(&pool, viewer(), SimpleSortMethod::UpdatedAt, drive(false))
            .await
            .is_empty(),
        "and never carry it"
    );
}

async fn grouped_by_kind(
    pool: &PgPool,
    databases: Expr<DatabaseLiteral>,
    forms: Expr<FormLiteral>,
) -> Vec<(String, usize, Uuid)> {
    expanded_dynamic_cursor_soup_grouped(
        pool,
        GroupedDynamicCursorArgs {
            user_id: viewer(),
            limit: 20,
            cursor: Query::Sort(
                SimpleSortMethod::UpdatedAt.into(),
                drive_of(Some(databases), Some(forms)),
            ),
            exclude_frecency: false,
            grouping: GroupingConfig {
                field: GroupByField::EntityType,
                group_key: None,
                per_group_limit: None,
            },
        },
    )
    .await
    .unwrap()
    .map(|info| (info.key, info.total_group_count, info.item.id()))
    .collect()
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn grouped_by_kind_named_databases_and_forms_fill_their_own_bins(pool: PgPool) {
    let databases = [ROADMAP, BUDGET, HIRING, INTAKE, SECRET]
        .into_iter()
        .map(|id| Expr::val(DatabaseLiteral::Id(id)))
        .reduce(Expr::or)
        .unwrap();
    let forms = [FEATURE_REQUESTS, INTAKE_FORM, FEEDBACK]
        .into_iter()
        .map(|id| Expr::val(FormLiteral::Id(id)))
        .reduce(Expr::or)
        .unwrap();

    assert_eq!(
        grouped_by_kind(&pool, databases, forms).await,
        vec![
            ("database".to_owned(), 4, INTAKE),
            ("database".to_owned(), 4, HIRING),
            ("database".to_owned(), 4, BUDGET),
            ("database".to_owned(), 4, ROADMAP),
            ("form".to_owned(), 3, FEEDBACK),
            ("form".to_owned(), 3, INTAKE_FORM),
            ("form".to_owned(), 3, FEATURE_REQUESTS),
        ]
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn grouped_requests_leave_out_broad_database_and_form_listings(pool: PgPool) {
    // Groups rank and count every row an arm admits: a broad arm would read
    // all of the viewer's database and form grants on every page.
    assert!(
        grouped_by_kind(&pool, include(), Expr::val(FormLiteral::Include))
            .await
            .is_empty()
    );
    assert_eq!(
        grouped_by_kind(
            &pool,
            Expr::val(DatabaseLiteral::ProjectId(PLANNING)),
            Expr::val(FormLiteral::Include),
        )
        .await,
        vec![("database".to_owned(), 1, ROADMAP)],
        "a folder names its databases; the broad form listing stays out"
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn share_source_splits_databases_and_forms_by_the_grant_on_them(pool: PgPool) {
    let shared_with_me = |source| {
        Expr::and(
            Expr::and(
                Expr::val(DatabaseLiteral::Include),
                Expr::is_not(Expr::val(DatabaseLiteral::Owner(
                    Owner::from_principal_str("macro|viewer@drive.test").unwrap(),
                ))),
            ),
            Expr::val(DatabaseLiteral::ShareSource(source)),
        )
    };
    assert_eq!(
        databases(&pool, viewer(), shared_with_me(ShareSource::Direct)).await,
        vec![BUDGET],
        "a grant naming the viewer is direct; one through a form over the \
         database is no share of the database"
    );
    assert_eq!(
        databases(&pool, viewer(), shared_with_me(ShareSource::TeamOrChannel)).await,
        vec![HIRING]
    );
    assert_eq!(
        databases(
            &pool,
            viewer(),
            Expr::or(
                Expr::val(DatabaseLiteral::ShareSource(ShareSource::Direct)),
                Expr::val(DatabaseLiteral::ShareSource(ShareSource::TeamOrChannel)),
            ),
        )
        .await,
        vec![HIRING, BUDGET, ROADMAP],
        "under OR, each literal checks its own grants"
    );
    assert_eq!(
        databases(
            &pool,
            viewer(),
            Expr::and(
                include(),
                Expr::is_not(Expr::val(DatabaseLiteral::ShareSource(ShareSource::Direct))),
            ),
        )
        .await,
        vec![INTAKE, HIRING],
        "a negated literal keeps what no direct grant reaches"
    );

    let forms = |source| {
        page_ids(
            &pool,
            viewer(),
            SimpleSortMethod::UpdatedAt,
            drive_of(
                None,
                Some(Expr::and(
                    Expr::val(FormLiteral::Include),
                    Expr::val(FormLiteral::ShareSource(source)),
                )),
            ),
        )
    };
    assert_eq!(
        forms(ShareSource::Direct).await,
        vec![FEEDBACK, INTAKE_FORM, FEATURE_REQUESTS],
        "every grant the viewer holds on these forms names them"
    );
    assert!(forms(ShareSource::TeamOrChannel).await.is_empty());
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn share_source_on_databases_binds_beside_a_document_share_source(pool: PgPool) {
    // Each arm names its own share source: the arrays are bound once and
    // every arm reads them at the same slots.
    let filter = EntityFilterAst {
        document_filter: Some(Arc::new(Expr::and(
            Expr::val(DocumentLiteral::Id(Uuid::nil())),
            Expr::val(DocumentLiteral::ShareSource(ShareSource::Direct)),
        ))),
        ..drive_of(
            Some(Expr::and(
                include(),
                Expr::val(DatabaseLiteral::ShareSource(ShareSource::TeamOrChannel)),
            )),
            Some(Expr::and(
                Expr::val(FormLiteral::Include),
                Expr::val(FormLiteral::ShareSource(ShareSource::Direct)),
            )),
        )
    };
    for sort in [
        SimpleSortMethod::UpdatedAt,
        SimpleSortMethod::CreatedAt,
        SimpleSortMethod::ViewedUpdated,
    ] {
        let mut ids = page_ids(&pool, viewer(), sort, filter.clone()).await;
        ids.sort();
        assert_eq!(
            ids,
            vec![HIRING, FEATURE_REQUESTS, INTAKE_FORM, FEEDBACK],
            "{sort:?}"
        );
    }

    let named = [ROADMAP, BUDGET, HIRING, INTAKE]
        .into_iter()
        .map(|id| Expr::val(DatabaseLiteral::Id(id)))
        .reduce(Expr::or)
        .unwrap();
    assert_eq!(
        grouped_by_kind(
            &pool,
            Expr::and(
                named,
                Expr::val(DatabaseLiteral::ShareSource(ShareSource::Direct)),
            ),
            Expr::and(
                Expr::val(FormLiteral::Id(FEEDBACK)),
                Expr::val(FormLiteral::ShareSource(ShareSource::TeamOrChannel)),
            ),
        )
        .await,
        vec![
            ("database".to_owned(), 2, BUDGET),
            ("database".to_owned(), 2, ROADMAP),
        ],
        "grouped queries bind the arrays at their own slots"
    );
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn hydrating_by_id_keeps_the_access_and_trash_rules(pool: PgPool) {
    let entities = [ROADMAP, LUNCH_POLL, OLD, SECRET, SURVEY]
        .map(|id| EntityType::Database.with_entity_string(id.to_string()));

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
        vec![LUNCH_POLL, ROADMAP],
        "an explicit id still names a poll's database, never a trashed or unreachable one"
    );
    let SoupItem::Database(poll) = &items[0] else {
        panic!("expected a database");
    };
    assert!(poll.is_hidden_in_drive);
}

#[sqlx::test(fixtures("test/drive.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn detail_joins_accept_mixed_soup_ids(pool: PgPool) {
    for detail in [
        include_str!("../expanded/dynamic/database_detail.sql"),
        include_str!("../expanded/dynamic/database_grouped_detail.sql"),
    ] {
        // Exercise the production fragments; SQLx cannot expand include_str! inside SQL.
        let query = format!(
            "WITH TopItems(item_type, id, sort_ts, sort_key, group_key, group_order, group_total_count, row_in_group) AS (
                VALUES
                    ('chat', 'legacy-chat-id', now(), 0::double precision, 'group', NULL::text, 3::bigint, 1::bigint),
                    ('project', 'db100000-0000-0000-0000-000000000002', now(), 0, 'group', NULL, 3, 2),
                    ('database', 'db100000-0000-0000-0000-000000000001', now(), 0, 'group', NULL, 3, 3)
            ), GroupedItems AS (SELECT * FROM TopItems), details AS ({detail})
            SELECT id FROM details"
        );
        let ids: Vec<String> = sqlx::query_scalar(&query).fetch_all(&pool).await.unwrap();
        assert_eq!(ids, vec![ROADMAP.to_string()]);
    }
}
