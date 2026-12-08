//! A document arm whose filter requires an assignee or project held by few
//! rows starts from those rows and checks access on each survivor
//! (`DocumentGrants::Referenced`); these compare it with the grant gate.

use super::*;
use crate::pg_soup_repo::candidate_gates::UUID_PATTERN;
use cowlike::CowLike;
use item_filters::ast::{
    calendar_event::CalendarEventLiteral,
    chat::ChatLiteral,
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

fn reference(definition: Uuid, entity_id: &str) -> Expr<PropertiesLiteral> {
    Expr::val(PropertiesLiteral {
        property_definition_id: definition,
        entity_type: Some(PropertyEntityType::Task),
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

#[test]
fn only_a_required_indexed_reference_starts_the_arm() {
    let mine = assigned_to("macro|me@example.test");
    let project = reference(SystemPropertyKey::PROJECT_UUID, PROJECT);
    let other_reference = reference(Uuid::from_u128(7), PROJECT);
    let status = Expr::val(PropertiesLiteral {
        property_definition_id: SystemPropertyKey::STATUS_UUID,
        entity_type: Some(PropertyEntityType::Task),
        value: PropertyMatchValue::SelectOption(Uuid::from_u128(1)),
    });
    let required = |properties| TaskReference::required_by(&tasks_where(properties));

    let found = required(Expr::and(status.clone(), mine.clone())).expect("required");
    assert_eq!(
        found.property_definition_id,
        SystemPropertyKey::ASSIGNEES_UUID
    );
    assert_eq!(found.entity_id.to_string(), "macro|me@example.test");
    assert!(required(project.clone()).is_some());
    // Rows without it can match, or no index lists its rows.
    assert_eq!(required(Expr::or(mine.clone(), project.clone())), None);
    assert_eq!(required(Expr::is_not(mine.clone())), None);
    assert_eq!(required(other_reference), None);
    assert_eq!(required(status), None);
    assert_eq!(
        TaskReference::required_by(&EntityFilterAst::mock_empty()),
        None
    );

    let sort = DynamicSort::from(SimpleSortMethod::UpdatedAt);
    let filter = tasks_where(mine);
    let flat = |grants| {
        let mut arrays = DocumentIdArrays::starting_at(first_document_id_slot(sort, false));
        build_query(&filter, false, sort, grants, &mut arrays)
            .sql()
            .to_owned()
    };
    let referenced = flat(DocumentGrants::Referenced(3));
    assert!(referenced.contains(&found_candidates(&filter, 3)));
    assert!(referenced.contains(&format!(
        "CASE WHEN bounded_documents.id ~ '{UUID_PATTERN}'"
    )));
    assert!(!referenced.contains("SELECT DISTINCT held.entity_id::text"));
    // With no reference to start from, the arm keeps the planned gate.
    let unreferenced = tasks_where(Expr::or(
        assigned_to("macro|me@example.test"),
        assigned_to(SOMEONE_ELSE),
    ));
    let mut arrays = DocumentIdArrays::starting_at(first_document_id_slot(sort, false));
    let joined = build_query(
        &unreferenced,
        false,
        sort,
        DocumentGrants::Referenced(3),
        &mut arrays,
    )
    .sql()
    .to_owned();
    assert!(!joined.contains("bounded_documents"));

    let grouping = GroupingConfig {
        field: GroupByField::EntityType,
        group_key: None,
        per_group_limit: None,
    };
    let mut arrays = DocumentIdArrays::starting_at(first_document_id_slot(sort, true));
    let (grouped, _) = build_grouped_query(
        &filter,
        false,
        &grouping,
        sort,
        DocumentGrants::Referenced(3),
        &mut arrays,
    );
    assert!(grouped.sql().contains(&found_candidates(&filter, 3)));
}

fn found_candidates(filter: &EntityFilterAst, rows: u32) -> String {
    TaskReference::required_by(filter)
        .expect("required")
        .candidates(rows)
}

/// The viewer is assigned A and C, which it can see, ISOLATED, which it
/// cannot, and a row whose entity id is not a uuid; someone else is assigned
/// B. B and D are in the project.
async fn seed(pool: &PgPool, viewer: &str) -> anyhow::Result<()> {
    let assignee = |user: &str| serde_json::json!({"type": "EntityReference", "value": [{"entity_type": "USER", "entity_id": user}]});
    let project = serde_json::json!({"type": "EntityReference", "value": [{"entity_type": "INITIATIVE", "entity_id": PROJECT}]});
    let rows: [(String, Uuid, Value); 7] = [
        (
            A.to_string(),
            SystemPropertyKey::ASSIGNEES_UUID,
            assignee(viewer),
        ),
        (
            C.to_string(),
            SystemPropertyKey::ASSIGNEES_UUID,
            assignee(viewer),
        ),
        (
            ISOLATED.to_string(),
            SystemPropertyKey::ASSIGNEES_UUID,
            assignee(viewer),
        ),
        (
            "not-a-uuid".to_owned(),
            SystemPropertyKey::ASSIGNEES_UUID,
            assignee(viewer),
        ),
        (
            B.to_string(),
            SystemPropertyKey::ASSIGNEES_UUID,
            assignee(SOMEONE_ELSE),
        ),
        (
            B.to_string(),
            SystemPropertyKey::PROJECT_UUID,
            project.clone(),
        ),
        (D.to_string(), SystemPropertyKey::PROJECT_UUID, project),
    ];
    for (entity_id, definition, value) in rows {
        sqlx::query!(
            "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES ($1, $2, 'TASK', $3, $4)",
            Uuid::now_v7(),
            entity_id,
            definition,
            value,
        )
        .execute(pool)
        .await?;
    }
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

async fn grants_for(pool: &PgPool, filter: &EntityFilterAst) -> anyhow::Result<DocumentGrants> {
    let viewer = viewer(pool).await?;
    let mut transaction = begin_dynamic_query(pool).await?;
    let sources = fetch_user_sources(&mut transaction, viewer.as_ref()).await?;
    Ok(DocumentGrants::count(&mut transaction, filter, &sources).await?)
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
    // The same rows, OR'ed with an assignee nobody has: no reference is
    // required, so the arm gates on the counted grants.
    let widened = |properties| {
        tasks_where(Expr::or(
            properties,
            assigned_to("macro|nobody@example.test"),
        ))
    };

    assert_eq!(
        grants_for(&pool, &mine).await?,
        DocumentGrants::Referenced(4)
    );
    assert_eq!(
        grants_for(&pool, &in_project).await?,
        DocumentGrants::Referenced(2)
    );
    let joined = widened(assigned_to(&viewer_id));
    assert!(matches!(
        grants_for(&pool, &joined).await?,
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
            widened(reference(SystemPropertyKey::PROJECT_UUID, PROJECT))
        )
        .await?
    );

    // Access is checked on each referenced row, never by reading the grants.
    let plan =
        explain_first_page_with(&pool, &viewer_id, &mine, DocumentGrants::Referenced(4)).await?;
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
async fn a_reference_held_by_many_rows_keeps_the_grant_gate(pool: PgPool) -> anyhow::Result<()> {
    let viewer_id = viewer(&pool).await?.to_string();
    let held = i32::try_from(MAX_NAMED_CANDIDATES)? + 1;
    sqlx::query!(
        r#"INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
           SELECT md5('many' || n)::uuid, md5('many-task' || n)::uuid::text, 'TASK', $1,
                  jsonb_build_object('type', 'EntityReference', 'value',
                      jsonb_build_array(jsonb_build_object('entity_type', 'USER', 'entity_id', $2::text)))
           FROM generate_series(1, $3::int) n"#,
        SystemPropertyKey::ASSIGNEES_UUID,
        viewer_id,
        held,
    )
    .execute(&pool)
    .await?;
    assert!(matches!(
        grants_for(&pool, &tasks_where(assigned_to(&viewer_id))).await?,
        DocumentGrants::Counted(_)
    ));
    Ok(())
}
