use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("mentions"))
)]
async fn mentions_are_recorded_and_participants_returned(pool: PgPool) -> Result<(), sqlx::Error> {
    let message_id = Uuid::from_u128(0x11111111_1111_1111_1111_111111111111);
    let mentions = vec![
        SimpleMention {
            entity_id: "user1".to_string(),
            entity_type: "user".to_string(),
        },
        SimpleMention {
            entity_id: "user2".to_string(),
            entity_type: "user".to_string(),
        },
        SimpleMention {
            entity_id: "document-one".to_string(),
            entity_type: "document".to_string(),
        },
    ];

    let mut user_mentions = seed_message_mentions(&pool, message_id, &mentions).await?;
    user_mentions.sort();
    assert_eq!(user_mentions, ["user1", "user2"]);

    let mut mentions_in_table = sqlx::query!(
        r#"
        SELECT m.entity_id, m.entity_type
        FROM comms_entity_mentions m
        WHERE m.source_entity_type = 'message' AND m.source_entity_id = $1
        "#,
        message_id.to_string()
    )
    .map(|row| SimpleMention {
        entity_id: row.entity_id,
        entity_type: row.entity_type,
    })
    .fetch_all(&pool)
    .await?;
    let by_type_and_id = |a: &SimpleMention, b: &SimpleMention| {
        a.entity_type
            .cmp(&b.entity_type)
            .then(a.entity_id.cmp(&b.entity_id))
    };
    mentions_in_table.sort_by(by_type_and_id);
    let mut expected = mentions;
    expected.sort_by(by_type_and_id);
    assert_eq!(mentions_in_table, expected);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels"))
)]
async fn seeded_messages_keep_a_given_id(pool: PgPool) -> Result<(), sqlx::Error> {
    let channel_id = Uuid::from_u128(0x11111111_1111_1111_1111_111111111111);
    let message_id = Uuid::from_u128(0x99999999_9999_9999_9999_999999999999);
    let seeded = seed_message(
        &pool,
        SeedMessageOptions {
            message_id: Some(message_id),
            channel_id,
            sender_id: "macro|user1@example.com".to_string(),
            content: "hello".to_string(),
            thread_id: None,
        },
    )
    .await?;
    assert_eq!(seeded.id, message_id);
    assert_eq!(seeded.channel_id, channel_id);
    assert_eq!(seeded.content, "hello");
    Ok(())
}
