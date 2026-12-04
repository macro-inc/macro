use super::*;
use crate::pg_soup_repo::{
    candidate_gates::initiative_gate,
    expanded::dynamic::{
        ExpandedDynamicCursorArgs, GroupedDynamicCursorArgs, expanded_dynamic_cursor_soup,
        expanded_dynamic_cursor_soup_grouped,
    },
};
use filter_ast::Expr;
use grouping_types::{GroupByField, GroupingConfig};
use item_filters::ast::{
    EntityFilterAst,
    calendar_event::CalendarEventLiteral,
    chat::ChatLiteral,
    document::DocumentLiteral,
    initiative::{DueBound, InitiativeLiteral},
    project::ProjectLiteral,
    properties::WholeDayZone,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::Identify;
use pagination_types::{CursorWithValAndFilter, Query, SimpleSortMethod, SortOn};
use soup_core::models::DynamicSortValue;
use std::sync::Arc;

fn filters() -> EntityFilterAst {
    EntityFilterAst {
        initiative_filter: Some(Arc::new(Expr::val(InitiativeLiteral::Include))),
        document_filter: Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil())))),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::Importance(false)))),
        project_filter: Some(Arc::new(Expr::val(ProjectLiteral::Importance(false)))),
        calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil())))),
        ..EntityFilterAst::default()
    }
}

fn due(at: &str) -> anyhow::Result<DueBound> {
    Ok(at.parse::<chrono::DateTime<chrono::Utc>>()?.into())
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user-1@test.com").unwrap()
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    fixtures("test/initiatives.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn initiatives_access_cursor_and_hydration(pool: PgPool) -> anyhow::Result<()> {
    let mut without_initiatives = filters();
    without_initiatives.initiative_filter = None;
    assert!(
        expanded_dynamic_cursor_soup(
            &pool,
            ExpandedDynamicCursorArgs {
                user_id: user(),
                limit: 20,
                cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), without_initiatives),
                exclude_frecency: false,
            }
        )
        .await?
        .is_empty(),
        "existing views do not opt into initiatives by default"
    );
    let sort = SimpleSortMethod::UpdatedAt;
    let first = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: user(),
            limit: 2,
            cursor: Query::Sort(sort.into(), filters()),
            exclude_frecency: false,
        },
    )
    .await?;
    assert_eq!(first.len(), 2);
    assert_eq!(
        first[0].id(),
        Uuid::from_u128(0xad000000000000000000000000000004)
    );
    assert_eq!(
        first[1].id(),
        Uuid::from_u128(0xad000000000000000000000000000003)
    );
    let second = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: user(),
            limit: 2,
            cursor: Query::Cursor(CursorWithValAndFilter {
                id: first[1].id(),
                limit: 2,
                val: pagination_types::CursorVal {
                    sort_type: sort.into(),
                    last_val: DynamicSortValue::Timestamp(
                        SoupItem::sort_on(sort)(&first[1]).last_val,
                    ),
                },
                filter: filters(),
            }),
            exclude_frecency: false,
        },
    )
    .await?;
    assert_eq!(
        second.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![
            Uuid::from_u128(0xad000000000000000000000000000002),
            Uuid::from_u128(0xad000000000000000000000000000001)
        ]
    );
    let ids = (1..=6)
        .map(|id| {
            EntityType::Initiative.with_entity_string(
                Uuid::from_u128(0xad000000000000000000000000000000 + id).to_string(),
            )
        })
        .collect::<Vec<_>>();
    let hydrated = by_ids(
        &pool,
        AdvancedSortParams {
            user_id: user(),
            entities: &ids,
        },
    )
    .await?;
    assert_eq!(
        hydrated.len(),
        4,
        "by-ID reads preserve the same access rules"
    );
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    fixtures("test/initiatives.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn initiative_listing_and_candidate_gate_share_access_rules(
    pool: PgPool,
) -> anyhow::Result<()> {
    // Visible: 1 direct share, 2 active channel, 3 team grant, 4 owner's team
    // link, 7 owner, 8 inherited from a folder. Hidden: 5 left channel, 6 no grant.
    let listed = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: user(),
            limit: 20,
            cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), filters()),
            exclude_frecency: false,
        },
    )
    .await?;
    assert_eq!(
        listed.iter().map(Identify::id).collect::<Vec<_>>(),
        vec![
            Uuid::from_u128(0xad000000000000000000000000000004),
            Uuid::from_u128(0xad000000000000000000000000000003),
            Uuid::from_u128(0xad000000000000000000000000000002),
            Uuid::from_u128(0xad000000000000000000000000000001),
            Uuid::from_u128(0xad000000000000000000000000000008),
            Uuid::from_u128(0xad000000000000000000000000000007),
        ]
    );

    #[expect(
        clippy::disallowed_methods,
        reason = "checks the gate SQL that initiative_gate generates"
    )]
    let gated: Vec<Uuid> = sqlx::query_scalar(&format!(
        r#"WITH user_source_ids AS (
            SELECT cp.channel_id::text AS source_id FROM comms_channel_participants cp
                WHERE cp.user_id = $1 AND cp.left_at IS NULL
            UNION ALL
            SELECT t.team_id::text FROM team_user t WHERE t.user_id = $1
            UNION ALL
            SELECT $1
        )
        SELECT candidate.id FROM unnest($2::uuid[]) candidate(id)
        WHERE {}
        ORDER BY candidate.id"#,
        initiative_gate("candidate.id::text", None,)
    ))
    .bind(user().as_ref())
    .bind(
        (1..=8)
            .map(|n| Uuid::from_u128(0xad000000000000000000000000000000 + n))
            .collect::<Vec<_>>(),
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        gated,
        vec![
            Uuid::from_u128(0xad000000000000000000000000000001),
            Uuid::from_u128(0xad000000000000000000000000000002),
            Uuid::from_u128(0xad000000000000000000000000000003),
            Uuid::from_u128(0xad000000000000000000000000000004),
            Uuid::from_u128(0xad000000000000000000000000000007),
            Uuid::from_u128(0xad000000000000000000000000000008),
        ]
    );
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    fixtures("test/initiatives.sql"),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn initiatives_grouping_and_property_enrichment(pool: PgPool) -> anyhow::Result<()> {
    let rows = expanded_dynamic_cursor_soup_grouped(
        &pool,
        GroupedDynamicCursorArgs {
            user_id: user(),
            limit: 20,
            cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), filters()),
            exclude_frecency: false,
            grouping: GroupingConfig {
                field: GroupByField::Property {
                    property_definition_id:
                        system_properties_core::model::SystemPropertyKey::STATUS_UUID,
                    entity_type: Some("INITIATIVE".into()),
                    bucketing: None,
                },
                group_key: None,
                per_group_limit: None,
            },
        },
    )
    .await?
    .collect::<Vec<_>>();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0].total_group_count, 6);
    let enriched = crate::pg_soup_repo::populate_properties(
        &pool,
        user(),
        rows.into_iter().map(|row| row.item).collect(),
    )
    .await?;
    let SoupItem::Initiative(item) = &enriched[0] else {
        panic!("expected initiative")
    };
    assert!(!item.extra.properties.is_empty());
    let mut filtered = filters();
    filtered.initiative_filter = Some(Arc::new(Expr::val(InitiativeLiteral::NameContains(
        "launch 2".into(),
    ))));
    let items = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: user(),
            limit: 20,
            cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), filtered),
            exclude_frecency: false,
        },
    )
    .await?;
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].id(),
        Uuid::from_u128(0xad000000000000000000000000000002)
    );
    // The fixture's initiative is due on Feb 10, a whole day held at 00:00 UTC.
    // A viewer in Los Angeles asks for "due by Feb 9" up to the end of their
    // Feb 9 and "due from Feb 10" from their Feb 10 midnight: read by instant,
    // the Feb 10 day falls on Feb 9 there.
    let los_angeles = WholeDayZone::new("America/Los_Angeles")?;
    for (literal, zone, expected) in [
        (
            InitiativeLiteral::DueBefore(due("2026-02-10T00:00:00Z")?),
            None,
            1,
        ),
        (
            InitiativeLiteral::DueAfter(due("2026-02-10T00:00:00Z")?),
            None,
            1,
        ),
        (
            InitiativeLiteral::DueBefore(due("2026-02-09T00:00:00Z")?),
            None,
            0,
        ),
        (
            InitiativeLiteral::DueBefore(due("2026-02-10T07:59:59.999Z")?),
            None,
            1,
        ),
        (
            InitiativeLiteral::DueAfter(due("2026-02-10T08:00:00Z")?),
            None,
            0,
        ),
        (
            InitiativeLiteral::DueBefore(due("2026-02-10T07:59:59.999Z")?),
            Some(&los_angeles),
            0,
        ),
        (
            InitiativeLiteral::DueAfter(due("2026-02-10T08:00:00Z")?),
            Some(&los_angeles),
            1,
        ),
        (
            InitiativeLiteral::DueBefore(due("2026-02-11T07:59:59.999Z")?),
            Some(&los_angeles),
            1,
        ),
    ] {
        let mut filter = filters();
        filter.initiative_filter = Some(Arc::new(Expr::val(literal.clone())));
        let items = expanded_dynamic_cursor_soup(
            &pool,
            ExpandedDynamicCursorArgs {
                user_id: user(),
                limit: 20,
                cursor: Query::Sort(
                    SimpleSortMethod::UpdatedAt.into(),
                    filter.with_whole_days_in(zone),
                ),
                exclude_frecency: false,
            },
        )
        .await?;
        assert_eq!(
            items.len(),
            expected,
            "{literal:?} in {zone:?}: due-date bounds exclude missing dates, include exact matches and read a whole day in the viewer's zone"
        );
    }
    Ok(())
}

#[sqlx::test(fixtures("test/access_paths.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn listings_and_per_row_gates_agree_on_every_access_path(pool: PgPool) -> anyhow::Result<()> {
    // See the fixture for each initiative's path. In descending update order:
    // the viewer sees direct, owner, folder, joined-channel and team grants
    // (1-4, 7), teammates' and their own team links (9, 17), and 16, reached
    // every way, once. Left and foreign channels (5, 6), another team's grant
    // and link (8, 10), the public link (11), bot grants (12-14), a grant on
    // another entity type (15) and no grant (18) stay out.
    let cases = [
        (
            "macro|viewer@paths.test",
            vec![
                Uuid::from_u128(0xa7000000000000000000000000000017),
                Uuid::from_u128(0xa7000000000000000000000000000016),
                Uuid::from_u128(0xa7000000000000000000000000000009),
                Uuid::from_u128(0xa7000000000000000000000000000007),
                Uuid::from_u128(0xa7000000000000000000000000000004),
                Uuid::from_u128(0xa7000000000000000000000000000003),
                Uuid::from_u128(0xa7000000000000000000000000000002),
                Uuid::from_u128(0xa7000000000000000000000000000001),
            ],
        ),
        (
            "macro|teammate@paths.test",
            vec![
                Uuid::from_u128(0xa7000000000000000000000000000017),
                Uuid::from_u128(0xa7000000000000000000000000000016),
                Uuid::from_u128(0xa7000000000000000000000000000009),
                Uuid::from_u128(0xa7000000000000000000000000000007),
            ],
        ),
        (
            "macro|outsider@paths.test",
            vec![
                Uuid::from_u128(0xa7000000000000000000000000000010),
                Uuid::from_u128(0xa7000000000000000000000000000008),
                Uuid::from_u128(0xa7000000000000000000000000000006),
            ],
        ),
        (
            "macro|loner@paths.test",
            vec![Uuid::from_u128(0xa7000000000000000000000000000010)],
        ),
    ];
    // Gate and by-id reads are asked about every initiative in the fixture.
    let all_ids = sqlx::query_scalar!("SELECT id FROM initiative")
        .fetch_all(&pool)
        .await?;
    assert_eq!(all_ids.len(), 18);

    for (viewer, expected) in cases {
        let user_id = MacroUserIdStr::parse_from_str(viewer)?;
        let listed = expanded_dynamic_cursor_soup(
            &pool,
            ExpandedDynamicCursorArgs {
                user_id: user_id.clone(),
                limit: 50,
                cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), filters()),
                exclude_frecency: false,
            },
        )
        .await?;
        assert_eq!(
            listed.iter().map(Identify::id).collect::<Vec<_>>(),
            expected,
            "flat listing for {viewer}"
        );

        // GraphQL hydrates initiatives through the same listing, naming them by id.
        let mut named = filters();
        named.initiative_filter = all_ids
            .iter()
            .map(|id| Expr::val(InitiativeLiteral::Id(*id)))
            .reduce(Expr::or)
            .map(Arc::new);
        let listed_by_id = expanded_dynamic_cursor_soup(
            &pool,
            ExpandedDynamicCursorArgs {
                user_id: user_id.clone(),
                limit: 50,
                cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), named),
                exclude_frecency: false,
            },
        )
        .await?;
        assert_eq!(
            listed_by_id.iter().map(Identify::id).collect::<Vec<_>>(),
            expected,
            "listing by id for {viewer}"
        );

        let grouped = expanded_dynamic_cursor_soup_grouped(
            &pool,
            GroupedDynamicCursorArgs {
                user_id: user_id.clone(),
                limit: 50,
                cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), filters()),
                exclude_frecency: false,
                grouping: GroupingConfig {
                    field: GroupByField::EntityType,
                    group_key: None,
                    per_group_limit: None,
                },
            },
        )
        .await?;
        assert_eq!(
            grouped.map(|row| row.item.id()).collect::<Vec<_>>(),
            expected,
            "grouped listing for {viewer}"
        );

        #[expect(
            clippy::disallowed_methods,
            reason = "checks the gate SQL that initiative_gate generates"
        )]
        let gated: Vec<Uuid> = sqlx::query_scalar(&format!(
            r#"WITH user_source_ids AS (
                SELECT cp.channel_id::text AS source_id FROM comms_channel_participants cp
                    WHERE cp.user_id = $1 AND cp.left_at IS NULL
                UNION ALL
                SELECT t.team_id::text FROM team_user t WHERE t.user_id = $1
                UNION ALL
                SELECT $1
            )
            SELECT candidate.id FROM unnest($2::uuid[]) candidate(id)
            WHERE {}
            ORDER BY candidate.id DESC"#,
            initiative_gate("candidate.id::text", None)
        ))
        .bind(viewer)
        .bind(&all_ids)
        .fetch_all(&pool)
        .await?;
        assert_eq!(gated, expected, "candidate gate for {viewer}");

        let entities = all_ids
            .iter()
            .map(|id| EntityType::Initiative.with_entity_string(id.to_string()))
            .collect::<Vec<_>>();
        let mut hydrated = by_ids(
            &pool,
            AdvancedSortParams {
                user_id: user_id.clone(),
                entities: &entities,
            },
        )
        .await?
        .iter()
        .map(Identify::id)
        .collect::<Vec<_>>();
        hydrated.sort_by(|a, b| b.cmp(a));
        assert_eq!(hydrated, expected, "by-id read for {viewer}");
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn project_folder_links_hydrate_on_initiative_and_backing_project(
    pool: PgPool,
) -> anyhow::Result<()> {
    let viewer = MacroUserIdStr::parse_from_str("macro|user-1@example.com").unwrap();
    let user_uuid = Uuid::now_v7();
    let parent_folder_id = Uuid::from_u128(0xfa000000000000000000000000000001);
    let backing_folder_id = Uuid::from_u128(0xfa000000000000000000000000000002);
    let initiative_id = Uuid::from_u128(0xfa000000000000000000000000000003);
    let share_perm_id = Uuid::from_u128(0xfa000000000000000000000000000004);
    let appearance_json = serde_json::to_value(model_entity::EntityAppearance {
        icon: None,
        color: Some(model_entity::AppearanceColor::Blue),
    })?;

    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'user-1@example.com', 'cus_soup_pf')"#,
        user_uuid,
        viewer.as_ref()
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'user-1@example.com', $2)"#,
        viewer.as_ref(),
        user_uuid
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "SharePermission" (id, "updatedAt") VALUES ($1, NOW())"#,
        share_perm_id.to_string()
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO initiative (id, name, owner_user_id, share_permission_id, appearance)
        VALUES ($1, 'Website Redesign', $2, $3, $4)
        "#,
        initiative_id,
        viewer.as_ref(),
        share_perm_id.to_string(),
        appearance_json
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO "Project" (id, name, "userId", "createdAt", "updatedAt")
        VALUES ($1, 'Acme Corp', $2, NOW(), NOW())
        "#,
        parent_folder_id.to_string(),
        viewer.as_ref()
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO "Project" (id, name, "userId", "parentId", initiative_id, "createdAt", "updatedAt")
        VALUES ($1, 'Website Redesign', $2, $3, $4, NOW(), NOW())
        "#,
        backing_folder_id.to_string(),
        viewer.as_ref(),
        parent_folder_id.to_string(),
        initiative_id
    )
    .execute(&pool)
    .await?;
    for (eid, etype) in [
        (initiative_id, "initiative"),
        (parent_folder_id, "project"),
        (backing_folder_id, "project"),
    ] {
        sqlx::query!(
            r#"
            INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
            VALUES ($1, $2, $3, 'user', 'owner')
            "#,
            eid,
            etype,
            viewer.as_ref()
        )
        .execute(&pool)
        .await?;
    }

    // 1. Initiative by_ids hydrates folder_id and parent_folder_id.
    let by_id_items = by_ids(
        &pool,
        AdvancedSortParams {
            user_id: viewer.clone(),
            entities: &[EntityType::Initiative.with_entity_string(initiative_id.to_string())],
        },
    )
    .await?;
    let [SoupItem::Initiative(init)] = by_id_items.as_slice() else {
        panic!("expected 1 initiative, got {by_id_items:?}");
    };
    assert_eq!(init.folder_id, Some(backing_folder_id));
    assert_eq!(init.parent_folder_id, Some(parent_folder_id));

    // 2. Dynamic expanded cursor hydrates both SoupInitiative and backing SoupProject.
    let mut both_filter = filters();
    both_filter.project_filter = Some(Arc::new(Expr::val(ProjectLiteral::ProjectIdSelf(
        backing_folder_id,
    ))));
    let listed = expanded_dynamic_cursor_soup(
        &pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer.clone(),
            limit: 10,
            cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), both_filter.clone()),
            exclude_frecency: false,
        },
    )
    .await?;
    assert_eq!(listed.len(), 2);
    let init_row = listed.iter().find_map(|item| match item {
        SoupItem::Initiative(i) => Some(i),
        _ => None,
    });
    let proj_row = listed.iter().find_map(|item| match item {
        SoupItem::Project(p) => Some(p),
        _ => None,
    });
    let init_row = init_row.expect("initiative present");
    assert_eq!(init_row.folder_id, Some(backing_folder_id));
    assert_eq!(init_row.parent_folder_id, Some(parent_folder_id));
    let proj_row = proj_row.expect("backing project present");
    assert_eq!(proj_row.initiative_id, Some(initiative_id));
    assert_eq!(proj_row.parent_id, Some(parent_folder_id));
    assert!(proj_row.appearance.is_some());

    // 3. Grouped listing hydrates the same fields.
    let grouped = expanded_dynamic_cursor_soup_grouped(
        &pool,
        GroupedDynamicCursorArgs {
            user_id: viewer.clone(),
            limit: 10,
            cursor: Query::Sort(SimpleSortMethod::UpdatedAt.into(), both_filter),
            exclude_frecency: false,
            grouping: GroupingConfig {
                field: GroupByField::EntityType,
                group_key: None,
                per_group_limit: None,
            },
        },
    )
    .await?
    .map(|row| row.item)
    .collect::<Vec<_>>();
    assert!(grouped.iter().any(|item| matches!(
        item,
        SoupItem::Initiative(i)
            if i.folder_id == Some(backing_folder_id) && i.parent_folder_id == Some(parent_folder_id)
    )));
    assert!(grouped.iter().any(|item| matches!(
        item,
        SoupItem::Project(p)
            if p.initiative_id == Some(initiative_id) && p.appearance.is_some()
    )));

    // 4. Unexpanded by_ids hydrates initiative_id and appearance on the backing folder.
    let unexpanded = crate::outbound::pg_soup_repo::unexpanded::by_ids::unexpanded_soup_by_ids(
        &pool,
        viewer,
        &[EntityType::Project.with_entity_string(backing_folder_id.to_string())],
    )
    .await?;
    let [SoupItem::Project(unexp_proj)] = unexpanded.as_slice() else {
        panic!("expected 1 project, got {unexpanded:?}");
    };
    assert_eq!(unexp_proj.initiative_id, Some(initiative_id));
    assert!(unexp_proj.appearance.is_some());

    Ok(())
}
