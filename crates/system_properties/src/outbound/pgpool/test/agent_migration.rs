//! The Agent migration adds the built-in field and keeps every team and
//! personal property already named Agent working, values untouched.

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use crate::domain::model::SystemPropertyKey;

const UP: &str = include_str!(
    "../../../../../macro_db_client/migrations/20261206052338_agent_property.up.sql"
);

const TEAM_AGENT: Uuid = Uuid::from_u128(0xa901);
const PERSONAL_AGENT: Uuid = Uuid::from_u128(0xa902);
const TEXT_AGENT: Uuid = Uuid::from_u128(0xa903);
const TAKEN_NAME: Uuid = Uuid::from_u128(0xa904);

const SEED: &str = r#"
INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('c1111111-1111-1111-1111-111111111111', 'planner@agent-field.test', 'planner@agent-field.test', 'cus_planner'),
    ('c2222222-2222-2222-2222-222222222222', 'writer@agent-field.test', 'writer@agent-field.test', 'cus_writer');
INSERT INTO "User" (id, email, name, "stripeCustomerId", macro_user_id) VALUES
    ('macro|planner@agent-field.test', 'planner@agent-field.test', 'Planner', 'cus_planner', 'c1111111-1111-1111-1111-111111111111'),
    ('macro|writer@agent-field.test', 'writer@agent-field.test', 'Writer', 'cus_writer', 'c2222222-2222-2222-2222-222222222222');
INSERT INTO team (id, name, owner_id) VALUES
    ('0e000000-0000-0000-0000-00000000bbbb', 'Planning', 'macro|planner@agent-field.test');
INSERT INTO property_definitions (id, team_id, user_id, display_name, data_type, is_multi_select, specific_entity_type) VALUES
    ('00000000-0000-0000-0000-00000000a901', '0e000000-0000-0000-0000-00000000bbbb', NULL, 'Agent', 'ENTITY', true, 'USER'),
    ('00000000-0000-0000-0000-00000000a902', NULL, 'macro|planner@agent-field.test', 'agent', 'ENTITY', false, 'USER'),
    ('00000000-0000-0000-0000-00000000a903', NULL, 'macro|writer@agent-field.test', 'Agent', 'STRING', false, NULL),
    ('00000000-0000-0000-0000-00000000a904', NULL, 'macro|writer@agent-field.test', 'Agent (custom)', 'STRING', false, NULL);
INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES
    ('00000000-0000-0000-0000-00000000e101', 'task-one', 'TASK', '00000000-0000-0000-0000-00000000a901', '{"type": "EntityReference", "value": [{"entity_id": "macro|writer@agent-field.test", "entity_type": "USER"}]}'),
    ('00000000-0000-0000-0000-00000000e102', 'task-one', 'TASK', '00000000-0000-0000-0000-00000000a903', '{"type": "String", "value": "the travel agent"}');
"#;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn custom_agent_properties_are_renamed_and_keep_their_values(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // The migrator has already added Agent. Take it away to stand where
    // production stands before the migration: custom properties may use the name.
    sqlx::query!(
        "DELETE FROM property_definitions WHERE id = $1",
        SystemPropertyKey::AGENT_UUID
    )
    .execute(&pool)
    .await?;
    sqlx::raw_sql(SEED).execute(&pool).await?;

    sqlx::raw_sql(UP).execute(&pool).await?;
    // It runs again without harm.
    sqlx::raw_sql(UP).execute(&pool).await?;

    let built_in = sqlx::query!(
        r#"SELECT display_name, data_type::text AS "data_type!", is_multi_select,
                  specific_entity_type::text AS specific_entity_type, is_system
           FROM property_definitions WHERE id = $1"#,
        SystemPropertyKey::AGENT_UUID
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(built_in.display_name, "Agent");
    assert_eq!(built_in.data_type, "ENTITY");
    assert!(!built_in.is_multi_select);
    assert_eq!(built_in.specific_entity_type.as_deref(), Some("USER"));
    assert!(built_in.is_system);

    // Custom values are not adopted: they stay on their own definitions.
    let assignments = sqlx::query!(
        "SELECT id, property_definition_id FROM entity_properties WHERE entity_id = 'task-one' ORDER BY id"
    )
    .fetch_all(&pool)
    .await?
    .into_iter()
    .map(|row| (row.id, row.property_definition_id))
    .collect::<Vec<_>>();
    assert_eq!(
        assignments,
        [
            (Uuid::from_u128(0xe101), TEAM_AGENT),
            (Uuid::from_u128(0xe102), TEXT_AGENT),
        ]
    );

    let names = sqlx::query!(
        "SELECT id, display_name FROM property_definitions WHERE id = ANY($1) ORDER BY id",
        &[TEAM_AGENT, PERSONAL_AGENT, TEXT_AGENT, TAKEN_NAME]
    )
    .fetch_all(&pool)
    .await?
    .into_iter()
    .map(|row| (row.id, row.display_name))
    .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            (TEAM_AGENT, "Agent (custom)".to_string()),
            (PERSONAL_AGENT, "agent (custom)".to_string()),
            // Its owner already has "Agent (custom)", so it takes its id instead.
            (
                TEXT_AGENT,
                "Agent (custom 00000000-0000-0000-0000-00000000a903)".to_string()
            ),
            (TAKEN_NAME, "Agent (custom)".to_string()),
        ]
    );

    // Every renamed property takes edits again.
    sqlx::query!(
        "UPDATE property_definitions SET display_name = 'Helper' WHERE id = $1",
        TEAM_AGENT
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE property_definitions SET updated_at = NOW() WHERE id = $1",
        TEXT_AGENT
    )
    .execute(&pool)
    .await?;
    Ok(())
}
