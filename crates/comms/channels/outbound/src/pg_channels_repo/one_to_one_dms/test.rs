use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::*;

const WITH_ADA: Uuid = Uuid::from_u128(0xd1);
const WITH_GRACE: Uuid = Uuid::from_u128(0xd2);
const GROUP: Uuid = Uuid::from_u128(0xd3);
const ADA_LEFT: Uuid = Uuid::from_u128(0xd4);
const BOT_LEFT: Uuid = Uuid::from_u128(0xd5);
const PRIVATE: Uuid = Uuid::from_u128(0xd6);
const BETWEEN_OTHERS: Uuid = Uuid::from_u128(0xd7);

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_direct_messages_the_user_is_in_with_one_other_active_member_count(pool: PgPool) {
    sqlx::query!(
        r#"
        INSERT INTO comms_channels (id, name, channel_type, owner_id, created_at, updated_at)
        VALUES ($1, NULL, 'direct_message', 'macro|ada@example.com', now(), now() - interval '1 hour'),
               ($2, NULL, 'direct_message', 'macro|grace@example.com', now(), now()),
               ($3, NULL, 'direct_message', 'macro|ada@example.com', now(), now()),
               ($4, NULL, 'direct_message', 'macro|ada@example.com', now(), now()),
               ($5, NULL, 'direct_message', 'macro|ada@example.com', now(), now()),
               ($6, 'pair', 'private', 'macro|ada@example.com', now(), now()),
               ($7, NULL, 'direct_message', 'macro|ada@example.com', now(), now())
        "#,
        WITH_ADA,
        WITH_GRACE,
        GROUP,
        ADA_LEFT,
        BOT_LEFT,
        PRIVATE,
        BETWEEN_OTHERS,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, role, user_id, left_at)
        VALUES ($1, 'member', 'macro|bot@agents.macro.invalid', NULL),
               ($1, 'member', 'macro|ada@example.com', NULL),
               ($2, 'member', 'macro|bot@agents.macro.invalid', NULL),
               ($2, 'member', 'macro|grace@example.com', NULL),
               ($3, 'member', 'macro|bot@agents.macro.invalid', NULL),
               ($3, 'member', 'macro|ada@example.com', NULL),
               ($3, 'member', 'macro|grace@example.com', NULL),
               ($4, 'member', 'macro|bot@agents.macro.invalid', NULL),
               ($4, 'member', 'macro|ada@example.com', now()),
               ($5, 'member', 'macro|bot@agents.macro.invalid', now()),
               ($5, 'member', 'macro|ada@example.com', NULL),
               ($6, 'member', 'macro|bot@agents.macro.invalid', NULL),
               ($6, 'member', 'macro|ada@example.com', NULL),
               ($7, 'member', 'macro|ada@example.com', NULL),
               ($7, 'member', 'macro|grace@example.com', NULL)
        "#,
        WITH_ADA,
        WITH_GRACE,
        GROUP,
        ADA_LEFT,
        BOT_LEFT,
        PRIVATE,
        BETWEEN_OTHERS,
    )
    .execute(&pool)
    .await
    .unwrap();
    let bot = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid").unwrap();
    let repo = PgChannelsRepo::new(pool);

    assert_eq!(
        repo.one_to_one_dms(&bot, 10).await.unwrap(),
        vec![WITH_GRACE, WITH_ADA]
    );
    assert_eq!(
        repo.one_to_one_dms(&bot, 1).await.unwrap(),
        vec![WITH_GRACE]
    );
}
