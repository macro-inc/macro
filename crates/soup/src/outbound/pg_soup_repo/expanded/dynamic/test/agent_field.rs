//! The Agent field is a single-select reference to an agent (`bot|<uuid>`)
//! on task rows: lists filter and group on it as on any entity property.

use super::*;
use crate::domain::models::DynamicSort;
use item_filters::ast::{
    calendar_event::CalendarEventLiteral,
    chat::ChatLiteral,
    document::DocumentLiteral,
    project::ProjectLiteral,
    properties::{EntityRefId, PropertiesLiteral, PropertyEntityType, PropertyMatchValue},
};
use macro_user_id::cowlike::CowLike;
use models_pagination::{Identify, Query, SimpleSortMethod};
use serde_json::json;
use system_properties::SystemPropertyKey;

const A: Uuid = uuid::uuid!("11111111-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
const B: Uuid = uuid::uuid!("11111111-bbbb-bbbb-bbbb-bbbbbbbbbbbb");
const C: Uuid = uuid::uuid!("11111111-cccc-cccc-cccc-cccccccccccc");
const FIRST: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a001";
const SECOND: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a002";
const PERSON: &str = "macro|someone@example.com";

/// Tasks A and B work under different agents; C has none, and its person
/// assignee is no agent.
async fn seed(pool: &PgPool) -> anyhow::Result<()> {
    let reference = |id: &str| json!({"type": "EntityReference", "value": [{"entity_type": "USER", "entity_id": id}]});
    for id in [A, B, C] {
        sqlx::query!(
            "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task') ON CONFLICT DO NOTHING",
            id.to_string(),
        )
        .execute(pool)
        .await?;
    }
    for (task, definition, value) in [
        (A, SystemPropertyKey::AGENT_UUID, reference(FIRST)),
        (B, SystemPropertyKey::AGENT_UUID, reference(SECOND)),
        (C, SystemPropertyKey::ASSIGNEES_UUID, reference(PERSON)),
    ] {
        sqlx::query!(
            "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES ($1, $2, 'TASK', $3, $4)",
            Uuid::now_v7(),
            task.to_string(),
            definition,
            value,
        )
        .execute(pool)
        .await?;
    }
    Ok(())
}

fn tasks(properties: Option<Expr<DocumentLiteral>>) -> EntityFilterAst {
    let documents = [A, B, C]
        .into_iter()
        .map(|id| Expr::val(DocumentLiteral::Id(id)))
        .reduce(Expr::or)
        .expect("three tasks");
    let documents = match properties {
        Some(properties) => Expr::and(documents, properties),
        None => documents,
    };
    EntityFilterAst {
        document_filter: Some(Arc::new(documents)),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::Importance(false)))),
        project_filter: Some(Arc::new(Expr::val(ProjectLiteral::Importance(false)))),
        calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil())))),
        ..EntityFilterAst::mock_empty()
    }
}

fn agent(id: &str) -> anyhow::Result<Expr<DocumentLiteral>> {
    Ok(Expr::val(DocumentLiteral::Property(PropertiesLiteral {
        property_definition_id: SystemPropertyKey::AGENT_UUID,
        entity_type: Some(PropertyEntityType::Task),
        value: PropertyMatchValue::EntityRef(EntityRefId::new(id.to_string())?),
    })))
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

#[sqlx::test(
    fixtures(
        path = "../../../../../../../macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn tasks_filter_on_their_agent(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;
    let matching = |properties| {
        let pool = pool.clone();
        async move {
            anyhow::Ok(
                expanded_dynamic_cursor_soup_with_projection(
                    &pool,
                    ExpandedDynamicCursorArgs {
                        user_id: viewer(&pool).await?,
                        limit: 20,
                        cursor: Query::Sort(
                            DynamicSort::Timestamp(SimpleSortMethod::UpdatedAt),
                            tasks(Some(properties)),
                        ),
                        exclude_frecency: false,
                    },
                    false,
                )
                .await?
                .iter()
                .map(|item| item.item.id())
                .collect::<Vec<_>>(),
            )
        }
    };
    assert_eq!(matching(agent(FIRST)?).await?, [A]);
    assert_eq!(matching(agent(SECOND)?).await?, [B]);
    // A person is never matched on the Agent field.
    assert!(matching(agent(PERSON)?).await?.is_empty());
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn tasks_group_by_their_agent(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;
    let mut placed = expanded_dynamic_cursor_soup_grouped(
        &pool,
        GroupedDynamicCursorArgs {
            user_id: viewer(&pool).await?,
            limit: 20,
            cursor: Query::Sort(
                DynamicSort::Timestamp(SimpleSortMethod::UpdatedAt),
                tasks(None),
            ),
            exclude_frecency: false,
            grouping: GroupingConfig {
                field: GroupByField::Property {
                    property_definition_id: SystemPropertyKey::AGENT_UUID,
                    entity_type: Some("TASK".to_string()),
                    bucketing: None,
                },
                group_key: None,
                per_group_limit: None,
            },
        },
    )
    .await?
    .map(|item| (item.key, item.item.id()))
    .collect::<Vec<_>>();
    placed.sort();
    assert_eq!(
        placed,
        [
            (String::new(), C),
            (FIRST.to_owned(), A),
            (SECOND.to_owned(), B)
        ]
    );
    Ok(())
}
