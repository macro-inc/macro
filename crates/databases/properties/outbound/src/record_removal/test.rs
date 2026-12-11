use macro_db_migrator::MACRO_DB_MIGRATIONS;
use properties_types::EntityType;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::delete_entity_values_in;

const COMPANIES: &str = "00000001-0000-0000-0000-00000000000c";
const REVENUE: &str = "00000001-0000-0000-0000-000000000012";

async fn value(pool: &PgPool, entity_id: &str, entity_type: &str, definition: &str, values: Value) {
    sqlx::query(
        "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
         VALUES ($1, $2, $3::property_entity_type, $4::uuid, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(entity_id)
    .bind(entity_type)
    .bind(definition)
    .bind(values)
    .execute(pool)
    .await
    .unwrap();
}

async fn values(pool: &PgPool) -> Vec<(String, String)> {
    sqlx::query_as("SELECT entity_type::text, entity_id FROM entity_properties ORDER BY 1, 2")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_records_own_values_go_and_references_to_it_stay(pool: PgPool) {
    let [gone, kept] = [Uuid::now_v7().to_string(), Uuid::now_v7().to_string()];
    let revenue = json!({ "type": "Number", "value": 10 });
    value(&pool, &gone, "COMPANY", REVENUE, revenue.clone()).await;
    value(&pool, &kept, "COMPANY", REVENUE, revenue.clone()).await;
    // The same id under another type is another entity.
    value(&pool, &gone, "CONTACT", REVENUE, revenue).await;
    let document = Uuid::now_v7().to_string();
    value(
        &pool,
        &document,
        "DOCUMENT",
        COMPANIES,
        json!({ "type": "EntityReference", "value": [{ "entity_type": "COMPANY", "entity_id": gone }] }),
    )
    .await;

    let mut conn = pool.acquire().await.unwrap();
    let deleted =
        delete_entity_values_in(&mut conn, EntityType::Company, std::slice::from_ref(&gone))
            .await
            .unwrap();

    assert_eq!(deleted, 1);
    let mut expected = vec![
        ("COMPANY".to_string(), kept),
        ("CONTACT".to_string(), gone),
        ("DOCUMENT".to_string(), document),
    ];
    expected.sort();
    assert_eq!(values(&pool).await, expected);
}
