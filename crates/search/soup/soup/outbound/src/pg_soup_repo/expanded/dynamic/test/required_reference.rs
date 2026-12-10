//! An arm whose filter requires an indexed reference (an assignee, a project)
//! held by few of its rows starts from those rows and checks access on each
//! survivor ([`ArmGates`]); these compare it with the grant gate.

use super::*;
use crate::pg_soup_repo::candidate_gates::UUID_PATTERN;
use crate::pg_soup_repo::expanded::dynamic::required_reference::INDEXED_REFERENCE_PROPERTIES;
use cowlike::CowLike;
use item_filters::ast::{
    calendar_event::CalendarEventLiteral,
    chat::ChatLiteral,
    database_row::DatabaseRowLiteral,
    initiative::InitiativeLiteral,
    project::ProjectLiteral,
    properties::{EntityRefId, PropertiesLiteral, PropertyEntityType, PropertyMatchValue},
};
use pagination_types::{Identify, Query, SimpleSortMethod};
use serde_json::Value;
use soup_core::models::{DynamicSort, grouping::ItemGroupingInfo};

const A: Uuid = uuid::uuid!("11111111-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
const B: Uuid = uuid::uuid!("11111111-bbbb-bbbb-bbbb-bbbbbbbbbbbb");
const C: Uuid = uuid::uuid!("11111111-cccc-cccc-cccc-cccccccccccc");
const D: Uuid = uuid::uuid!("11111111-dddd-dddd-dddd-dddddddddddd");
/// The fixture grants nothing on this document.
const ISOLATED: Uuid = uuid::uuid!("11111111-9999-9999-9999-999999999999");
const PROJECT: &str = "44444444-0000-0000-0000-000000000001";
const SOMEONE_ELSE: &str = "macro|someone-else@example.test";
/// A project and a chat the viewer can see, and ones it cannot.
const PROJECT_A: Uuid = uuid::uuid!("aaaaaaaa-ffff-ffff-ffff-ffffffffffff");
const PROJECT_ISOLATED: Uuid = uuid::uuid!("99999999-ffff-ffff-ffff-ffffffffffff");
const CHAT_A: Uuid = uuid::uuid!("22222222-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
const CHAT_ISOLATED: Uuid = uuid::uuid!("22222222-9999-9999-9999-999999999999");

fn reference(definition: Uuid, entity_id: &str) -> Expr<PropertiesLiteral> {
    typed_reference(definition, entity_id, Some(PropertyEntityType::Task))
}

/// A reference any entity type's rows may hold.
fn any_reference(definition: Uuid, entity_id: &str) -> Expr<PropertiesLiteral> {
    typed_reference(definition, entity_id, None)
}

fn typed_reference(
    definition: Uuid,
    entity_id: &str,
    entity_type: Option<PropertyEntityType>,
) -> Expr<PropertiesLiteral> {
    Expr::val(PropertiesLiteral {
        property_definition_id: definition,
        entity_type,
        value: PropertyMatchValue::EntityRef(
            EntityRefId::new(entity_id.to_owned()).expect("entity ref"),
        ),
    })
}

fn assigned_to(user: &str) -> Expr<PropertiesLiteral> {
    reference(SystemPropertyKey::ASSIGNEES_UUID, user)
}

fn tasks_where(properties: Expr<PropertiesLiteral>) -> EntityFilterAst {
    EntityFilterAst {
        properties_filter: Some(Arc::new(properties)),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::Importance(false)))),
        project_filter: Some(Arc::new(Expr::val(ProjectLiteral::Importance(false)))),
        calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil())))),
        ..EntityFilterAst::mock_empty()
    }
}

/// Every arm the reference can apply to: documents, chats, projects,
/// initiatives and database rows, and calendar events when grouped.
fn anything_where(properties: Expr<PropertiesLiteral>) -> EntityFilterAst {
    EntityFilterAst {
        properties_filter: Some(Arc::new(properties)),
        initiative_filter: Some(Arc::new(Expr::val(InitiativeLiteral::Include))),
        database_row_filter: Some(Arc::new(Expr::val(DatabaseRowLiteral::Include))),
        ..EntityFilterAst::mock_empty()
    }
}

/// Every arm starts from the filter's reference, with `rows` of its rows.
fn every_arm(filter: &EntityFilterAst, rows: u32) -> ArmGates {
    ArmGates::referenced(
        DocumentGrants::Estimated,
        ReferencedArms::every_arm(
            RequiredPropertyReference::required_by(filter).expect("required"),
            rows,
        ),
    )
}

#[test]
fn only_a_required_indexed_reference_starts_the_arm() {
    let mine = assigned_to("macro|me@example.test");
    let project = reference(SystemPropertyKey::PROJECT_UUID, PROJECT);
    let company = any_reference(SystemPropertyKey::COMPANIES_UUID, PROJECT);
    let other_reference = reference(Uuid::from_u128(7), PROJECT);
    let status = Expr::val(PropertiesLiteral {
        property_definition_id: SystemPropertyKey::STATUS_UUID,
        entity_type: Some(PropertyEntityType::Task),
        value: PropertyMatchValue::SelectOption(Uuid::from_u128(1)),
    });
    let required = |properties| RequiredPropertyReference::required_by(&tasks_where(properties));

    let found = required(Expr::and(status.clone(), mine.clone())).expect("required");
    assert_eq!(
        found.property_definition_id,
        SystemPropertyKey::ASSIGNEES_UUID
    );
    assert_eq!(found.entity_id.to_string(), "macro|me@example.test");
    assert_eq!(found.entity_type, Some(PropertyEntityType::Task));
    assert!(required(project.clone()).is_some());
    assert!(required(company).is_some());
    // Rows without it can match, or no index lists its rows.
    assert_eq!(required(Expr::or(mine.clone(), project.clone())), None);
    assert_eq!(required(Expr::is_not(mine.clone())), None);
    assert_eq!(required(other_reference), None);
    assert_eq!(required(status), None);
    assert_eq!(
        RequiredPropertyReference::required_by(&EntityFilterAst::mock_empty()),
        None
    );

    let sort = DynamicSort::from(SimpleSortMethod::UpdatedAt);
    let filter = tasks_where(mine);
    let flat = |filter: &EntityFilterAst, gates: ArmGates| {
        let mut arrays = DocumentIdArrays::starting_at(first_document_id_slot(sort, false));
        build_query(filter, false, sort, gates, &mut arrays)
            .sql()
            .to_owned()
    };
    let referenced = flat(&filter, every_arm(&filter, 3));
    assert!(referenced.contains(&found_candidates(
        &filter,
        ReferenceArm::Documents,
        "d.id",
        false
    )));
    // A task reference reads only the task rows.
    assert!(referenced.contains("ep_bound.entity_type IN ('TASK')"));
    assert!(referenced.contains(&format!(
        "CASE WHEN bounded_documents.id ~ '{UUID_PATTERN}'"
    )));
    assert!(!referenced.contains("SELECT DISTINCT held.entity_id::text"));
    // With no reference to start from, the arm keeps the planned gate.
    let unreferenced = tasks_where(Expr::or(
        assigned_to("macro|me@example.test"),
        assigned_to(SOMEONE_ELSE),
    ));
    let joined = flat(&unreferenced, DocumentGrants::Estimated.into());
    assert!(!joined.contains("bounded_documents"));

    // A reference of any entity type starts every arm that reads properties:
    // chats and projects probe access per survivor, and the arms whose access
    // is not a grant on the item keep it and read only the referenced rows.
    let anything = anything_where(any_reference(
        SystemPropertyKey::ASSIGNEES_UUID,
        "macro|me@example.test",
    ));
    let every = flat(&anything, every_arm(&anything, 3));
    assert!(every.contains("ep_bound.entity_type IN ('DOCUMENT', 'TASK')"));
    for (arm, id, uuid_id) in [
        (ReferenceArm::Chats, "c.id", false),
        (ReferenceArm::Projects, "p.id", false),
        (ReferenceArm::Initiatives, "i.id", true),
        (ReferenceArm::DatabaseRows, "r.id", true),
    ] {
        assert!(
            every.contains(&found_candidates(&anything, arm, id, uuid_id)),
            "{arm:?}: {every}"
        );
    }
    for alias in ["bounded_chats", "bounded_projects"] {
        assert!(every.contains(&format!("CASE WHEN {alias}.id ~ '{UUID_PATTERN}'")));
    }
    let planned = flat(&anything, DocumentGrants::Estimated.into());
    assert!(!planned.contains("ep_bound"));

    let grouping = GroupingConfig {
        field: GroupByField::EntityType,
        group_key: None,
        per_group_limit: None,
    };
    let grouped_sql = |filter: &EntityFilterAst| {
        let mut arrays = DocumentIdArrays::starting_at(first_document_id_slot(sort, true));
        let (grouped, _) = build_grouped_query(
            filter,
            false,
            &grouping,
            sort,
            every_arm(filter, 3),
            &mut arrays,
        );
        grouped.sql().to_owned()
    };
    assert!(grouped_sql(&filter).contains(&found_candidates(
        &filter,
        ReferenceArm::Documents,
        "d.id",
        false
    )));
    let grouped_every = grouped_sql(&anything);
    for (arm, id, uuid_id) in [
        (ReferenceArm::Chats, "c.id", false),
        (ReferenceArm::Projects, "p.id", false),
        (ReferenceArm::CalendarEvents, "event.id", true),
    ] {
        assert!(
            grouped_every.contains(&found_candidates(&anything, arm, id, uuid_id)),
            "{arm:?}: {grouped_every}"
        );
    }
}

fn found_candidates(
    filter: &EntityFilterAst,
    arm: ReferenceArm,
    id_sql: &str,
    uuid_id: bool,
) -> String {
    let references = ReferencedArms::every_arm(
        RequiredPropertyReference::required_by(filter).expect("required"),
        3,
    );
    references
        .arm(arm)
        .expect("referenced")
        .candidates(id_sql, uuid_id)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_list_matches_the_partial_reference_indexes(pool: PgPool) -> anyhow::Result<()> {
    let indexes = sqlx::query!(
        r#"
        SELECT index.relname AS "index!", pg_get_expr(i.indpred, i.indrelid) AS "predicate!"
        FROM pg_index i
        JOIN pg_class index ON index.oid = i.indexrelid
        JOIN pg_am am ON am.oid = index.relam
        JOIN pg_opclass opclass ON opclass.oid = i.indclass[0]
        WHERE i.indrelid = 'entity_properties'::regclass
            AND am.amname = 'gin'
            AND opclass.opcname = 'jsonb_path_ops'
            AND i.indnatts = 1
            AND pg_get_expr(i.indexprs, i.indrelid) = '("values" -> ''value''::text)'
            AND i.indpred IS NOT NULL
        ORDER BY index.relname
        "#
    )
    .fetch_all(&pool)
    .await?;
    // Only an index that lists one property's rows, and every row of it.
    let mut listed: Vec<(String, Uuid)> = indexes
        .into_iter()
        .filter_map(|row| {
            let definition = row
                .predicate
                .strip_prefix("(property_definition_id = '")?
                .strip_suffix("'::uuid)")?;
            Some((row.index, Uuid::parse_str(definition).ok()?))
        })
        .collect();
    listed.sort();
    let mut expected: Vec<(String, Uuid)> = INDEXED_REFERENCE_PROPERTIES
        .iter()
        .map(|indexed| (indexed.index.to_owned(), indexed.property_definition_id))
        .collect();
    expected.sort();
    assert_eq!(listed, expected);
    Ok(())
}

/// The viewer is assigned tasks A and C, which it can see, ISOLATED, which it
/// cannot, and a row whose entity id is not a uuid; someone else is assigned
/// B. B and D are in the project. The viewer is also assigned project A and
/// chat A, which it can see, and the isolated project and chat, which it
/// cannot; chat A is in the project.
async fn seed(pool: &PgPool, viewer: &str) -> anyhow::Result<()> {
    let assignee = |user: &str| serde_json::json!({"type": "EntityReference", "value": [{"entity_type": "USER", "entity_id": user}]});
    let project = serde_json::json!({"type": "EntityReference", "value": [{"entity_type": "INITIATIVE", "entity_id": PROJECT}]});
    let assigned = |id: String, entity_type: &'static str| {
        (
            id,
            entity_type,
            SystemPropertyKey::ASSIGNEES_UUID,
            assignee(viewer),
        )
    };
    let rows: [(String, &str, Uuid, Value); 12] = [
        assigned(A.to_string(), "TASK"),
        assigned(C.to_string(), "TASK"),
        assigned(ISOLATED.to_string(), "TASK"),
        assigned("not-a-uuid".to_owned(), "TASK"),
        (
            B.to_string(),
            "TASK",
            SystemPropertyKey::ASSIGNEES_UUID,
            assignee(SOMEONE_ELSE),
        ),
        (
            B.to_string(),
            "TASK",
            SystemPropertyKey::PROJECT_UUID,
            project.clone(),
        ),
        (
            D.to_string(),
            "TASK",
            SystemPropertyKey::PROJECT_UUID,
            project.clone(),
        ),
        assigned(PROJECT_A.to_string(), "PROJECT"),
        assigned(PROJECT_ISOLATED.to_string(), "PROJECT"),
        assigned(CHAT_A.to_string(), "CHAT"),
        assigned(CHAT_ISOLATED.to_string(), "CHAT"),
        (
            CHAT_A.to_string(),
            "CHAT",
            SystemPropertyKey::PROJECT_UUID,
            project,
        ),
    ];
    for (entity_id, entity_type, definition, value) in rows {
        sqlx::query!(
            "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES ($1, $2, $3::text::property_entity_type, $4, $5)",
            Uuid::now_v7(),
            entity_id,
            entity_type,
            definition,
            value,
        )
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Assigns the viewer `rows` entities of `entity_type` that do not exist.
async fn assign_many(
    pool: &PgPool,
    viewer: &str,
    entity_type: &str,
    rows: usize,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
           SELECT gen_random_uuid(), gen_random_uuid()::text, $4::text::property_entity_type, $1,
                  jsonb_build_object('type', 'EntityReference', 'value',
                      jsonb_build_array(jsonb_build_object('entity_type', 'USER', 'entity_id', $2::text)))
           FROM generate_series(1, $3::int) n"#,
        SystemPropertyKey::ASSIGNEES_UUID,
        viewer,
        i32::try_from(rows)?,
        entity_type,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn viewer(pool: &PgPool) -> anyhow::Result<MacroUserIdStr<'static>> {
    let owner = sqlx::query_scalar!(
        r#"SELECT owner FROM "Document" WHERE id = $1"#,
        A.to_string()
    )
    .fetch_one(pool)
    .await?;
    Ok(MacroUserIdStr::parse_from_str(&owner)?.into_owned())
}

async fn gates_for(
    pool: &PgPool,
    filter: &EntityFilterAst,
    grouped: bool,
) -> anyhow::Result<ArmGates> {
    let viewer = viewer(pool).await?;
    let mut transaction = begin_dynamic_query(pool).await?;
    let sources = fetch_user_sources(&mut transaction, viewer.as_ref()).await?;
    Ok(ArmGates::count(&mut transaction, filter, &sources, grouped).await?)
}

/// Which arms start from the reference, and with how many rows.
async fn referenced_arms(
    pool: &PgPool,
    filter: &EntityFilterAst,
    grouped: bool,
) -> anyhow::Result<Vec<ReferenceArm>> {
    let gates = gates_for(pool, filter, grouped).await?;
    Ok(ReferenceArm::ALL
        .into_iter()
        .filter(|&arm| gates.referenced_arm(arm).is_some())
        .collect())
}

async fn flat(pool: &PgPool, filter: EntityFilterAst) -> anyhow::Result<Vec<Uuid>> {
    Ok(expanded_dynamic_cursor_soup_with_projection(
        pool,
        ExpandedDynamicCursorArgs {
            user_id: viewer(pool).await?,
            limit: 20,
            cursor: Query::Sort(DynamicSort::Timestamp(SimpleSortMethod::UpdatedAt), filter),
            exclude_frecency: false,
        },
        false,
    )
    .await?
    .iter()
    .map(|item| item.item.id())
    .collect())
}

async fn grouped(pool: &PgPool, filter: EntityFilterAst) -> anyhow::Result<Vec<(Uuid, usize)>> {
    let items: Vec<ItemGroupingInfo> = expanded_dynamic_cursor_soup_grouped(
        pool,
        GroupedDynamicCursorArgs {
            user_id: viewer(pool).await?,
            limit: 20,
            cursor: Query::Sort(DynamicSort::Timestamp(SimpleSortMethod::UpdatedAt), filter),
            exclude_frecency: false,
            grouping: GroupingConfig {
                field: GroupByField::EntityType,
                group_key: None,
                per_group_limit: None,
            },
        },
    )
    .await?
    .collect();
    Ok(items
        .iter()
        .map(|item| (item.item.id(), item.total_group_count))
        .collect())
}

/// Whether each `entity_access` scan under `node` runs inside a subplan.
fn access_reads(node: &Value, in_subplan: bool, reads: &mut Vec<bool>) {
    let in_subplan = in_subplan || node.get("Subplan Name").is_some();
    if node["Relation Name"] == "entity_access" {
        reads.push(in_subplan);
    }
    for child in node["Plans"].as_array().into_iter().flatten() {
        access_reads(child, in_subplan, reads);
    }
}

/// The same rows, OR'ed with an assignee nobody has: no reference is
/// required, so every arm gates on the caller's grants.
fn widened(
    filter: fn(Expr<PropertiesLiteral>) -> EntityFilterAst,
    properties: Expr<PropertiesLiteral>,
) -> EntityFilterAst {
    filter(Expr::or(
        properties,
        any_reference(
            SystemPropertyKey::ASSIGNEES_UUID,
            "macro|nobody@example.test",
        ),
    ))
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_referenced_list_returns_what_the_grant_gate_returns(pool: PgPool) -> anyhow::Result<()> {
    let viewer_id = viewer(&pool).await?.to_string();
    seed(&pool, &viewer_id).await?;
    let mine = tasks_where(assigned_to(&viewer_id));
    let in_project = tasks_where(reference(SystemPropertyKey::PROJECT_UUID, PROJECT));

    assert_eq!(
        referenced_arms(&pool, &mine, false).await?,
        [ReferenceArm::Documents]
    );
    assert_eq!(
        referenced_arms(&pool, &in_project, false).await?,
        [ReferenceArm::Documents]
    );
    let joined = widened(tasks_where, assigned_to(&viewer_id));
    assert!(referenced_arms(&pool, &joined, false).await?.is_empty());
    assert!(matches!(
        gates_for(&pool, &joined, false).await?.documents,
        DocumentGrants::Counted(_)
    ));

    // ISOLATED is assigned but not shared, and the non-uuid row names no
    // document: neither is listed, and neither fails the page.
    let assigned = flat(&pool, mine.clone()).await?;
    assert_eq!(assigned, [C, A]);
    assert_eq!(assigned, flat(&pool, joined.clone()).await?);
    assert_eq!(
        grouped(&pool, mine.clone()).await?,
        grouped(&pool, joined).await?
    );
    assert_eq!(
        flat(&pool, in_project.clone()).await?,
        flat(
            &pool,
            widened(
                tasks_where,
                reference(SystemPropertyKey::PROJECT_UUID, PROJECT)
            )
        )
        .await?
    );

    // Access is checked on each referenced row, never by reading the grants.
    let plan = explain_first_page_with(&pool, &viewer_id, &mine, every_arm(&mine, 4)).await?;
    let mut reads = Vec::new();
    access_reads(&plan[0]["Plan"], false, &mut reads);
    assert!(
        !reads.is_empty() && reads.iter().all(|in_subplan| *in_subplan),
        "the page read the viewer's grants: {plan}"
    );
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn chats_and_projects_start_from_their_own_rows(pool: PgPool) -> anyhow::Result<()> {
    let viewer_id = viewer(&pool).await?.to_string();
    seed(&pool, &viewer_id).await?;
    let mine = anything_where(any_reference(SystemPropertyKey::ASSIGNEES_UUID, &viewer_id));
    let in_project = anything_where(any_reference(SystemPropertyKey::PROJECT_UUID, PROJECT));

    assert_eq!(
        referenced_arms(&pool, &mine, false).await?,
        [
            ReferenceArm::Documents,
            ReferenceArm::Chats,
            ReferenceArm::Projects,
            ReferenceArm::Initiatives,
            ReferenceArm::DatabaseRows,
        ]
    );
    assert!(
        referenced_arms(&pool, &mine, true)
            .await?
            .contains(&ReferenceArm::CalendarEvents)
    );

    // The isolated project and chat are assigned but not shared.
    let assigned = flat(&pool, mine.clone()).await?;
    for listed in [A, C, PROJECT_A, CHAT_A] {
        assert!(assigned.contains(&listed), "{listed} missing: {assigned:?}");
    }
    for hidden in [ISOLATED, PROJECT_ISOLATED, CHAT_ISOLATED, B] {
        assert!(!assigned.contains(&hidden), "{hidden} listed: {assigned:?}");
    }
    let joined = widened(
        anything_where,
        any_reference(SystemPropertyKey::ASSIGNEES_UUID, &viewer_id),
    );
    assert_eq!(assigned, flat(&pool, joined.clone()).await?);
    assert_eq!(
        grouped(&pool, mine.clone()).await?,
        grouped(&pool, joined).await?
    );
    let in_project_listed = flat(&pool, in_project.clone()).await?;
    assert_eq!(in_project_listed.len(), 3, "{in_project_listed:?}");
    for listed in [CHAT_A, B, D] {
        assert!(in_project_listed.contains(&listed));
    }
    assert_eq!(
        in_project_listed,
        flat(
            &pool,
            widened(
                anything_where,
                any_reference(SystemPropertyKey::PROJECT_UUID, PROJECT)
            )
        )
        .await?
    );

    // A reference that names its entity type reads only that type's rows.
    let projects_only = anything_where(typed_reference(
        SystemPropertyKey::ASSIGNEES_UUID,
        &viewer_id,
        Some(PropertyEntityType::Project),
    ));
    assert_eq!(flat(&pool, projects_only).await?, [PROJECT_A]);

    let plan = explain_first_page_with(&pool, &viewer_id, &mine, every_arm(&mine, 4)).await?;
    let mut reads = Vec::new();
    access_reads(&plan[0]["Plan"], false, &mut reads);
    assert!(
        reads.len() >= 3 && reads.iter().all(|in_subplan| *in_subplan),
        "the page read the viewer's grants: {plan}"
    );
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn each_arm_counts_only_its_own_rows(pool: PgPool) -> anyhow::Result<()> {
    let viewer_id = viewer(&pool).await?.to_string();
    seed(&pool, &viewer_id).await?;
    // More task rows than an arm checks: the document arm keeps the grant
    // gate, and chats and projects, whose few rows these do not count
    // against, still start from theirs.
    assign_many(&pool, &viewer_id, "TASK", MAX_NAMED_CANDIDATES + 1).await?;
    let mine = anything_where(any_reference(SystemPropertyKey::ASSIGNEES_UUID, &viewer_id));
    assert_eq!(
        referenced_arms(&pool, &mine, false).await?,
        [
            ReferenceArm::Chats,
            ReferenceArm::Projects,
            ReferenceArm::Initiatives,
            ReferenceArm::DatabaseRows,
        ]
    );
    let gates = gates_for(&pool, &mine, false).await?;
    assert!(matches!(gates.documents, DocumentGrants::Counted(_)));
    let tasks = tasks_where(assigned_to(&viewer_id));
    assert!(referenced_arms(&pool, &tasks, false).await?.is_empty());
    let joined = widened(
        anything_where,
        any_reference(SystemPropertyKey::ASSIGNEES_UUID, &viewer_id),
    );
    assert_eq!(flat(&pool, mine.clone()).await?, flat(&pool, joined).await?);

    // And past the budget on its own rows, the project arm keeps its gate too.
    assign_many(&pool, &viewer_id, "PROJECT", MAX_NAMED_CANDIDATES + 1).await?;
    assert_eq!(
        referenced_arms(&pool, &mine, false).await?,
        [
            ReferenceArm::Chats,
            ReferenceArm::Initiatives,
            ReferenceArm::DatabaseRows,
        ]
    );
    Ok(())
}
