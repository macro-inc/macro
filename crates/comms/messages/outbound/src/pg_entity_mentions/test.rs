use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn records_mentions_against_their_source_document(
    pool: PgPool,
) -> Result<(), rootcause::Report> {
    let mentions = vec![
        NewEntityMention {
            entity_type: "thread".to_string(),
            entity_id: "thread-7".to_string(),
        },
        NewEntityMention {
            entity_type: "document".to_string(),
            entity_id: "doc-9".to_string(),
        },
    ];

    let inserted = PgEntityMentions::new(pool.clone())
        .record_mentions(
            "document",
            "task-1",
            Some("macro|owner@example.com"),
            &mentions,
        )
        .await?;
    assert_eq!(inserted, 2);

    let rows = sqlx::query!(
        r#"
        SELECT source_entity_type, source_entity_id, entity_type, entity_id, user_id
        FROM comms_entity_mentions
        ORDER BY entity_id
        "#,
    )
    .fetch_all(&pool)
    .await?;

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].entity_type, "document");
    assert_eq!(rows[0].entity_id, "doc-9");
    assert_eq!(rows[1].entity_type, "thread");
    assert_eq!(rows[1].entity_id, "thread-7");
    for row in &rows {
        assert_eq!(row.source_entity_type, "document");
        assert_eq!(row.source_entity_id, "task-1");
        assert_eq!(row.user_id.as_deref(), Some("macro|owner@example.com"));
    }

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recording_nothing_writes_nothing(pool: PgPool) -> Result<(), rootcause::Report> {
    let inserted = PgEntityMentions::new(pool.clone())
        .record_mentions("document", "task-1", None, &[])
        .await?;
    assert_eq!(inserted, 0);

    let count = sqlx::query_scalar!(r#"SELECT COUNT(*) FROM comms_entity_mentions"#)
        .fetch_one(&pool)
        .await?;
    assert_eq!(count, Some(0));

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_by_source_forgets_only_those_sources(
    pool: PgPool,
) -> Result<(), rootcause::Report> {
    let store = PgEntityMentions::new(pool.clone());
    let mention = [NewEntityMention {
        entity_type: "user".to_string(),
        entity_id: "macro|someone@example.com".to_string(),
    }];
    for source in ["doc-a", "doc-b", "doc-c"] {
        store
            .record_mentions("document", source, None, &mention)
            .await?;
    }

    let deleted = store
        .delete_mentions_by_source(&["doc-a".to_string(), "doc-b".to_string()])
        .await?;
    assert_eq!(deleted, 2);

    let left = sqlx::query_scalar!(r#"SELECT source_entity_id FROM comms_entity_mentions"#)
        .fetch_all(&pool)
        .await?;
    assert_eq!(left, ["doc-c"]);

    Ok(())
}
