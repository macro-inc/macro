use std::sync::Arc;

use channels::outbound::pg_channels_repo::PgChannelsRepo;
use connection_gateway_client::client::ConnectionGatewayClient;
use documents::domain::events::{DocumentDeletedMetadata, DocumentUpdatedMetadata};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use models_properties::shared::EntityReference;
use properties::domain::events::EntityPropertyUpdatedMetadata;
use serde_json::json;
use sqlx::PgPool;
use team_agents::domain::tasks_changed::TaskTeammate;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::brain_status::HarnessActivityAudience;

const AGENT: &str = "macro|bot@agents.macro.invalid";
const ADA: &str = "macro|ada@example.com";
const TEAM: Uuid = Uuid::from_u128(0x33);
const WITH_ADA: Uuid = Uuid::from_u128(0xd1);
const TASK: &str = "0193a4f0-0000-7000-8000-000000000001";
const PEOPLE_ONLY_TASK: &str = "0193a4f0-0000-7000-8000-000000000002";

fn assignees(users: &[&str]) -> PropertyValue {
    PropertyValue::EntityRef(
        users
            .iter()
            .map(|user| EntityReference {
                entity_id: (*user).to_owned(),
                entity_type: EntityType::User,
                specific_message_id: None,
            })
            .collect(),
    )
}

fn property_updated(
    entity_type: EntityType,
    definition: Uuid,
    previous_value: Option<PropertyValue>,
    value: Option<PropertyValue>,
) -> TaskEvents {
    TaskEvents::PropertyMacroEvent(PropertyMacroEvent::entity_property_updated(
        EntityPropertyUpdatedMetadata {
            entity_property_id: Uuid::from_u128(1),
            entity_id: TASK.to_owned(),
            entity_type,
            property_definition_id: definition,
            actor_user_id: None,
            actor: None,
            on_behalf_of: None,
            source: None,
            inherited_from_project: None,
            value,
            previous_value,
            updated_at: "2026-12-01T10:00:00Z".parse().unwrap(),
        },
    ))
}

#[test]
fn an_assignees_change_names_who_it_added_and_who_it_removed() {
    assert_eq!(
        task_change(&property_updated(
            EntityType::Task,
            SystemPropertyKey::Assignees.uuid(),
            Some(assignees(&[AGENT])),
            Some(assignees(&[ADA])),
        )),
        Some(TaskChange {
            task_id: TASK.to_owned(),
            named_users: vec![AGENT.to_owned(), ADA.to_owned()],
        })
    );
}

#[test]
fn any_other_change_to_a_task_names_nobody_and_a_change_to_another_entity_is_ignored() {
    let status = Some(PropertyValue::SelectOption(vec![Uuid::from_u128(9)]));
    assert_eq!(
        task_change(&property_updated(
            EntityType::Task,
            SystemPropertyKey::Status.uuid(),
            None,
            status.clone(),
        )),
        Some(TaskChange {
            task_id: TASK.to_owned(),
            named_users: Vec::new(),
        })
    );
    assert_eq!(
        task_change(&property_updated(
            EntityType::Document,
            SystemPropertyKey::Status.uuid(),
            None,
            status,
        )),
        None
    );
}

#[test]
fn a_rename_or_a_deleted_task_is_a_change_but_another_deleted_document_is_not() {
    let renamed = TaskEvents::DocumentMacroEvent(DocumentMacroEvent::updated(
        TASK,
        DocumentUpdatedMetadata {
            appearance_change: None,
            document_id: TASK.to_owned(),
            owner: Owner::User(MacroUserIdStr::parse_from_str(ADA).unwrap().into_owned()),
            actor_user_id: None,
            actor: None,
            on_behalf_of: None,
            document_name: Some("Renamed".to_owned()),
            previous_project_id: None,
            project_id: None,
            file_type: None,
            is_task: Some(true),
            share_permission_updated: false,
            lost_access: Vec::new(),
        },
    ));
    let deleted = |sub_type| {
        TaskEvents::DocumentMacroEvent(DocumentMacroEvent::deleted(
            TASK,
            DocumentDeletedMetadata {
                document_id: TASK.to_owned(),
                sub_type,
                actor_user_id: None,
                actor: None,
                on_behalf_of: None,
                project_id: None,
            },
        ))
    };
    let change = Some(TaskChange {
        task_id: TASK.to_owned(),
        named_users: Vec::new(),
    });

    assert_eq!(task_change(&renamed), change);
    assert_eq!(task_change(&deleted(Some(DocumentSubType::Task))), change);
    assert_eq!(task_change(&deleted(None)), None);
}

/// The agent on its team, a 1:1 direct message with Ada, [`TASK`] assigned
/// to the agent and Ada, and [`PEOPLE_ONLY_TASK`] to Ada alone.
async fn agent_with_tasks(pool: &PgPool) {
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, 'ada@example.com', 'ada@example.com', 'cus_ada'),
               ($2, 'bot@agents.macro.invalid', 'bot@agents.macro.invalid', 'cus_bot')
        "#,
        Uuid::from_u128(0x11),
        Uuid::from_u128(0x22),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ('macro|ada@example.com', 'ada@example.com', $1),
               ('macro|bot@agents.macro.invalid', 'bot@agents.macro.invalid', $2)
        "#,
        Uuid::from_u128(0x11),
        Uuid::from_u128(0x22),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', 'macro|ada@example.com')",
        TEAM,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO team_agents (user_id, team_id, created_by, persona_seed, purchase_key)
        VALUES ('macro|bot@agents.macro.invalid', $1, 'macro|ada@example.com',
                '{"name": "Bot", "job_description": "", "personality": ""}', 'invite-1')
        "#,
        TEAM,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO comms_channels (id, name, channel_type, owner_id, created_at, updated_at)
        VALUES ($1, NULL, 'direct_message', 'macro|ada@example.com', now(), now())
        "#,
        WITH_ADA,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, role, user_id)
        VALUES ($1, 'member', 'macro|bot@agents.macro.invalid'),
               ($1, 'member', 'macro|ada@example.com')
        "#,
        WITH_ADA,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
        VALUES ($1, $3, 'TASK', $5, $6),
               ($2, $4, 'TASK', $5, $7)
        "#,
        Uuid::from_u128(0xe1),
        Uuid::from_u128(0xe2),
        TASK,
        PEOPLE_ONLY_TASK,
        SystemPropertyKey::Assignees.uuid(),
        json!({"type": "EntityReference", "value": [
            {"entity_type": "USER", "entity_id": AGENT},
            {"entity_type": "USER", "entity_id": ADA},
        ]}),
        json!({"type": "EntityReference", "value": [
            {"entity_type": "USER", "entity_id": ADA},
        ]}),
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_tasks_teammates_are_its_agent_assignees_and_the_agents_a_change_named(pool: PgPool) {
    agent_with_tasks(&pool).await;
    let teammates = PgTaskTeammates::new(pool.clone());
    let agent = TaskTeammate {
        agent: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        team_id: TEAM,
    };

    let assigned = teammates
        .teammates(&TaskChange {
            task_id: TASK.to_owned(),
            named_users: Vec::new(),
        })
        .await
        .unwrap();
    let people_only = teammates
        .teammates(&TaskChange {
            task_id: PEOPLE_ONLY_TASK.to_owned(),
            named_users: vec![ADA.to_owned()],
        })
        .await
        .unwrap();
    let taken_off = teammates
        .teammates(&TaskChange {
            task_id: PEOPLE_ONLY_TASK.to_owned(),
            named_users: vec![AGENT.to_owned(), ADA.to_owned()],
        })
        .await
        .unwrap();

    assert_eq!(assigned, vec![agent.clone()]);
    assert_eq!(people_only, Vec::new());
    assert_eq!(taken_off, vec![agent]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_change_to_an_agents_task_reaches_its_dm_viewers_without_content(pool: PgPool) {
    agent_with_tasks(&pool).await;
    let gateway = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/track/channel/{WITH_ADA}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([AGENT, ADA])))
        .mount(&gateway)
        .await;
    Mock::given(method("POST"))
        .and(path("/message/batch_send_unique"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"receipts": []})))
        .expect(1)
        .mount(&gateway)
        .await;
    let pushes = TasksChangedPushes::new(
        PgTaskTeammates::new(pool.clone()),
        HarnessActivityAudience::new(
            pool.clone(),
            PgChannelsRepo::new(pool.clone()),
            Arc::new(ConnectionGatewayClient::new(
                "internal".to_owned(),
                gateway.uri(),
            )),
        ),
    );

    handle(
        &pushes,
        &property_updated(
            EntityType::Task,
            SystemPropertyKey::Status.uuid(),
            None,
            Some(PropertyValue::SelectOption(vec![Uuid::from_u128(9)])),
        ),
    )
    .await;

    let sent = gateway
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.url.path() == "/message/batch_send_unique")
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&sent.body).unwrap(),
        json!({
            "messages": [{
                "message_content": {"team_agent_id": AGENT, "channel_id": WITH_ADA},
                "entity": {"entity_type": "user", "entity_id": ADA},
                "message_type": "team_agent_tasks_changed",
            }],
        })
    );
}
