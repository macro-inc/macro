use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

type Result<T> = std::result::Result<T, sqlx::Error>;

const CHANNEL: Uuid = Uuid::from_u128(0x11111111_1111_1111_1111_111111111111);
const OTHER_CHANNEL: Uuid = Uuid::from_u128(0x33333333_3333_3333_3333_333333333333);

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels"))
)]
async fn search_projection_preserves_author_and_sender(pool: PgPool) -> Result<()> {
    let search = PgChannelMessageSearch::new(pool.clone());
    let message_id = macro_uuid::generate_uuid_v7();
    for author in [Some("unique-archive-bot"), None] {
        sqlx::query!(
            r#"
            INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, sender_id, content, imported_author)
            VALUES ($1, 'channel', $2::uuid::text, 'macro|user1@example.com', 'Historical content', $3)
            ON CONFLICT (id) DO UPDATE SET imported_author = EXCLUDED.imported_author
            "#,
            message_id,
            CHANNEL,
            author,
        )
        .execute(&pool)
        .await?;
        let result = search
            .channel_message(CHANNEL, message_id)
            .await?
            .expect("the message is in the channel");
        assert_eq!(result.message.imported_author.as_deref(), author);
        assert_eq!(result.message.sender_id, "macro|user1@example.com");
        assert_eq!(result.message.content, "Historical content");
        assert_eq!(result.message.message_id, message_id);
        assert!(result.mentions.is_empty());
    }
    assert!(
        search
            .channel_message(Uuid::nil(), message_id)
            .await?
            .is_none()
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels"))
)]
async fn search_projection_renders_mentions(pool: PgPool) -> Result<()> {
    let search = PgChannelMessageSearch::new(pool.clone());
    let message_id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        r#"
        INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, sender_id, content)
        VALUES ($1, 'channel', $2::uuid::text, 'macro|user1@example.com', 'hi');
        "#,
        message_id,
        CHANNEL,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO comms_entity_mentions (id, source_entity_type, source_entity_id, entity_type, entity_id)
        VALUES ($1, 'message', $2, 'user', 'macro|user2@example.com')
        "#,
        macro_uuid::generate_uuid_v7(),
        message_id.to_string(),
    )
    .execute(&pool)
    .await?;
    let result = search
        .channel_message(CHANNEL, message_id)
        .await?
        .expect("the message is in the channel");
    assert_eq!(result.mentions, ["user:macro|user2@example.com"]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels"))
)]
async fn deletion_states_cover_only_existing_messages(pool: PgPool) -> Result<()> {
    let search = PgChannelMessageSearch::new(pool.clone());
    assert!(search.message_deletion_states(&[]).await?.is_empty());
    let messages = seed(&pool).await?;
    let missing = Uuid::nil();
    let states = search
        .message_deletion_states(&[messages[0], messages[3], missing])
        .await?;
    assert_eq!(states.len(), 2);
    assert_eq!(states[&messages[0]], None);
    assert!(states[&messages[3]].is_some());
    Ok(())
}

async fn seed(pool: &Pool<Postgres>) -> Result<Vec<Uuid>> {
    let mut ids: Vec<_> = (0..4).map(|_| macro_uuid::generate_uuid_v7()).collect();
    ids.sort_unstable();
    sqlx::query!(
        r#"
        INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, sender_id, content, created_at, deleted_at)
        SELECT id, 'channel', channel_id::text, 'macro|user1@example.com', 'history',
               '2020-01-01T00:00:00.123456Z'::timestamptz, deleted_at
        FROM UNNEST($1::uuid[], $2::uuid[], $3::timestamptz[]) AS rows(id, channel_id, deleted_at)
        "#,
        &ids,
        &[CHANNEL, CHANNEL, OTHER_CHANNEL, CHANNEL],
        &[None, None, None, Some(Utc::now())] as &[Option<DateTime<Utc>>],
    )
    .execute(pool)
    .await?;
    Ok(ids)
}

async fn backfill(
    pool: &PgPool,
    limit: i64,
    after: Option<(DateTime<Utc>, Uuid)>,
    channel_ids: Option<&[Uuid]>,
    only_deleted: Option<bool>,
) -> Result<Vec<ChannelMessageBackfillRow>> {
    PgChannelMessageSearch::new(pool.clone())
        .channel_messages_for_backfill(ChannelMessageBackfillPage {
            limit,
            after,
            channel_ids,
            only_deleted,
        })
        .await
}

fn ids(rows: &[ChannelMessageBackfillRow]) -> Vec<Uuid> {
    rows.iter().map(|row| row.message_id).collect()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels"))
)]
async fn backfill_includes_replies_but_not_document_messages(pool: Pool<Postgres>) -> Result<()> {
    let messages = seed(&pool).await?;
    let reply = macro_uuid::generate_uuid_v7();
    let document_message = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        r#"
        INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, thread_id, sender_id, content, created_at)
        VALUES ($1, 'channel', $2, $3, 'macro|user1@example.com', 'reply', '2020-01-02T00:00:00Z'),
               ($4, 'document', 'doc-backfill-test', NULL, 'macro|user1@example.com', 'document', '2020-01-02T00:00:00Z')
        "#,
        reply,
        CHANNEL.to_string(),
        messages[0],
        document_message,
    )
    .execute(&pool)
    .await?;
    let mut cursor = None;
    let mut found = Vec::new();
    loop {
        let page = backfill(&pool, 1, cursor, None, None).await?;
        let Some(row) = page.last() else { break };
        cursor = Some((row.created_at, row.message_id));
        found.extend(ids(&page));
    }
    assert_eq!(found, [messages, vec![reply]].concat());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels"))
)]
async fn backfill_scope_and_deletion_filters(pool: Pool<Postgres>) -> Result<()> {
    let messages = seed(&pool).await?;
    let all = backfill(&pool, 10, None, None, None).await?;
    assert_eq!(ids(&all), messages);

    for (filter, expected) in [
        (None, vec![messages[0], messages[1], messages[3]]),
        (Some(false), vec![messages[0], messages[1]]),
        (Some(true), vec![messages[3]]),
    ] {
        let rows = backfill(&pool, 10, None, Some(&[CHANNEL]), filter).await?;
        assert_eq!(ids(&rows), expected);
        assert!(rows.iter().all(|row| row.channel_id == CHANNEL));
    }
    for scope in [vec![], vec![Uuid::nil()]] {
        assert!(
            backfill(&pool, 10, None, Some(&scope), None)
                .await?
                .is_empty()
        );
    }
    let multiple = backfill(
        &pool,
        10,
        None,
        Some(&[CHANNEL, OTHER_CHANNEL, CHANNEL]),
        None,
    )
    .await?;
    assert_eq!(ids(&multiple), messages);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels"))
)]
async fn backfill_keyset_preserves_timestamp_ties_after_deletion(
    pool: Pool<Postgres>,
) -> Result<()> {
    let messages = seed(&pool).await?;
    let first = backfill(&pool, 1, None, Some(&[CHANNEL]), Some(false)).await?;
    assert_eq!(ids(&first), vec![messages[0]]);
    let cursor = Some((first[0].created_at, first[0].message_id));
    // Removing a row from the active scan would shift an offset past the next
    // message. The keyset must still return the other row at this timestamp.
    sqlx::query!(
        "UPDATE comms_messages SET deleted_at = now() WHERE id = $1",
        messages[0]
    )
    .execute(&pool)
    .await?;
    let second = backfill(&pool, 1, cursor, Some(&[CHANNEL]), Some(false)).await?;
    assert_eq!(ids(&second), vec![messages[1]]);
    assert_eq!(first[0].created_at, second[0].created_at);
    let end = backfill(
        &pool,
        1,
        Some((second[0].created_at, second[0].message_id)),
        Some(&[CHANNEL]),
        Some(false),
    )
    .await?;
    assert!(end.is_empty());
    Ok(())
}
