use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

async fn insert_foreign_entity(
    pool: &PgPool,
    stored_for_id: &str,
    stored_for_auth_entity: &str,
) -> anyhow::Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query!(
        r#"
        INSERT INTO foreign_entity (
            id,
            foreign_entity_id,
            foreign_entity_source,
            stored_for_id,
            stored_for_auth_entity
        )
        VALUES ($1, $2, 'github_pull_request', $3, $4)
        "#,
        id,
        id.to_string(),
        stored_for_id,
        stored_for_auth_entity,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

/// The batch grants exactly the entities the single-entity query grants.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn foreign_entities_with_access_matches_single_entity_access(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::new_v4().to_string();
    let mine = insert_foreign_entity(&pool, "macro|me@example.com", "user").await?;
    let teams = insert_foreign_entity(&pool, &team, "team").await?;
    let others = insert_foreign_entity(&pool, "macro|other@example.com", "user").await?;
    // A team id stored as a user id grants nothing: the pair must match.
    let wrong_kind = insert_foreign_entity(&pool, &team, "user").await?;
    let ids = [mine, teams, others, wrong_kind, Uuid::new_v4()];
    let source_ids = vec!["macro|me@example.com".to_string(), team];
    let source_auth_entities = vec!["user".to_string(), "team".to_string()];

    let granted =
        foreign_entities_with_access(&pool, &ids, &source_ids, &source_auth_entities).await?;

    assert_eq!(granted, HashSet::from([mine, teams]));
    for id in ids {
        let single =
            has_foreign_entity_access(&pool, &id, &source_ids, &source_auth_entities).await?;
        assert_eq!(granted.contains(&id), single, "{id}");
    }
    Ok(())
}
