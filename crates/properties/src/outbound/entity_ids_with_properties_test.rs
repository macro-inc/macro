//! Integration tests for the search properties backfill's entity id pages.

use super::entity_properties_get_query::{
    EntityIdsWithPropertiesFilter, get_entity_ids_with_properties,
};
use chrono::{DateTime, TimeZone, Utc};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use models_properties::EntityType;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

fn at(hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 30, hour, minute, 0)
        .single()
        .expect("a valid time")
}

async fn seed_definition(pool: &Pool<Postgres>, display_name: &str) -> Uuid {
    let def_id = macro_uuid::generate_uuid_v7();
    sqlx::query(
        r#"
        INSERT INTO property_definitions (id, display_name, data_type, is_multi_select, is_system)
        VALUES ($1, $2, 'BOOLEAN', false, true)
        "#,
    )
    .bind(def_id)
    .bind(display_name)
    .execute(pool)
    .await
    .expect("seed definition");
    def_id
}

async fn seed_row(
    pool: &Pool<Postgres>,
    definition_id: Uuid,
    entity_id: &str,
    entity_type: &str,
    updated_at: DateTime<Utc>,
) {
    sqlx::query(
        r#"
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values, updated_at)
        VALUES ($1, $2, $3::property_entity_type, $4, '{"type": "Boolean", "value": true}', $5)
        "#,
    )
    .bind(macro_uuid::generate_uuid_v7())
    .bind(entity_id)
    .bind(entity_type)
    .bind(definition_id)
    .bind(updated_at)
    .execute(pool)
    .await
    .expect("seed entity property");
}

fn window<'a>(after_entity_id: Option<&'a str>) -> EntityIdsWithPropertiesFilter<'a> {
    EntityIdsWithPropertiesFilter {
        after_entity_id,
        updated_after: Some(at(22, 27)),
        updated_before: Some(at(23, 35)),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_window_reads_only_entities_with_a_property_written_in_it(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let flag = seed_definition(&pool, "Flag").await;
    let other = seed_definition(&pool, "Other").await;
    seed_row(&pool, flag, "doc-before", "DOCUMENT", at(22, 26)).await;
    seed_row(&pool, flag, "doc-at-start", "DOCUMENT", at(22, 27)).await;
    seed_row(&pool, flag, "doc-in", "DOCUMENT", at(23, 0)).await;
    seed_row(&pool, other, "doc-in", "DOCUMENT", at(23, 1)).await;
    seed_row(&pool, flag, "doc-at-end", "DOCUMENT", at(23, 35)).await;
    seed_row(&pool, flag, "doc-old-and-new", "DOCUMENT", at(20, 0)).await;
    seed_row(&pool, other, "doc-old-and-new", "DOCUMENT", at(23, 10)).await;
    seed_row(&pool, flag, "task-in", "TASK", at(23, 0)).await;

    let ids =
        get_entity_ids_with_properties(&pool, EntityType::Document, window(None), 100).await?;

    assert_eq!(ids, ["doc-at-start", "doc-in", "doc-old-and-new"]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_entity_edited_out_of_the_window_moves_no_other_past_a_page(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let flag = seed_definition(&pool, "Flag").await;
    for entity_id in ["doc-a", "doc-b", "doc-c", "doc-d", "doc-e"] {
        seed_row(&pool, flag, entity_id, "DOCUMENT", at(23, 0)).await;
    }

    let first =
        get_entity_ids_with_properties(&pool, EntityType::Document, window(None), 2).await?;
    sqlx::query("UPDATE entity_properties SET updated_at = $1 WHERE entity_id = 'doc-a'")
        .bind(at(23, 50))
        .execute(&pool)
        .await?;
    let second = get_entity_ids_with_properties(
        &pool,
        EntityType::Document,
        window(first.last().map(String::as_str)),
        2,
    )
    .await?;
    let third = get_entity_ids_with_properties(
        &pool,
        EntityType::Document,
        window(second.last().map(String::as_str)),
        2,
    )
    .await?;

    assert_eq!(first, ["doc-a", "doc-b"]);
    assert_eq!(second, ["doc-c", "doc-d"]);
    assert_eq!(third, ["doc-e"]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_a_window_each_entity_of_the_type_is_read_once(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let flag = seed_definition(&pool, "Flag").await;
    let other = seed_definition(&pool, "Other").await;
    for (entity_id, entity_type) in [
        ("doc-1", "DOCUMENT"),
        ("doc-2", "DOCUMENT"),
        ("doc-3", "DOCUMENT"),
        ("task-1", "TASK"),
    ] {
        seed_row(&pool, flag, entity_id, entity_type, at(10, 0)).await;
        seed_row(&pool, other, entity_id, entity_type, at(23, 0)).await;
    }

    let mut read = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let page = get_entity_ids_with_properties(
            &pool,
            EntityType::Document,
            EntityIdsWithPropertiesFilter {
                after_entity_id: after.as_deref(),
                ..EntityIdsWithPropertiesFilter::default()
            },
            2,
        )
        .await?;
        let Some(last) = page.last().cloned() else {
            break;
        };
        read.extend(page);
        after = Some(last);
    }

    assert_eq!(read, ["doc-1", "doc-2", "doc-3"]);
    Ok(())
}
