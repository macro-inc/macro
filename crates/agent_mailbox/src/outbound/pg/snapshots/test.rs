use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use crate::outbound::pg::test::insert_user;

const ADA: &str = "macro|ada-1@agents.macro.invalid";
const GRACE: &str = "macro|grace@example.com";
const EVE: &str = "macro|eve@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

/// A channel Ada and Grace are in, which Eve left.
async fn insert_channel(pool: &PgPool) -> Uuid {
    let channel_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO comms_channels (id, channel_type, owner_id) VALUES ($1, 'private', $2)",
        channel_id,
        GRACE,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, role, user_id, left_at)
        VALUES ($1, 'member', $2, NULL), ($1, 'member', $3, NULL), ($1, 'member', $4, now())
        "#,
        channel_id,
        ADA,
        GRACE,
        EVE,
    )
    .execute(pool)
    .await
    .unwrap();
    channel_id
}

fn snapshot(channel_id: Uuid) -> MailSnapshot {
    MailSnapshot {
        snapshot_id: MailSnapshotId::generate(),
        agent_user_id: user(ADA),
        channel_id,
        message_id: ProviderMessageId("m-1".to_owned()),
        subject: "Quarterly numbers".to_owned(),
        from: "sender@example.com".to_owned(),
        to: vec![
            "ada@agents.example.com".to_owned(),
            "b@example.com".to_owned(),
        ],
        date: Some("2026-12-03T09:00:00Z".parse().unwrap()),
        excerpt: "Hi Ada, the numbers are in.".to_owned(),
        attachment_count: 2,
        created_at: "2026-12-03T10:00:00Z".parse().unwrap(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stores_a_snapshot_once_per_agent_message_and_channel(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let channel_id = insert_channel(&pool).await;
    let snapshots = PgMailSnapshots::new(pool);
    let first = snapshot(channel_id);

    let stored = snapshots.store(&first).await.unwrap();
    let again = snapshots.store(&snapshot(channel_id)).await.unwrap();

    assert_eq!(stored, StoredSnapshot::Created(first.snapshot_id));
    assert_eq!(again, StoredSnapshot::Existing(first.snapshot_id));
    assert_eq!(
        snapshots.snapshot(first.snapshot_id).await.unwrap(),
        Some(first)
    );
    assert_eq!(
        snapshots
            .snapshot(MailSnapshotId(Uuid::from_u128(1)))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_same_message_in_another_channel_is_another_snapshot(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let first_channel = insert_channel(&pool).await;
    let second_channel = insert_channel(&pool).await;
    let snapshots = PgMailSnapshots::new(pool);

    let first = snapshots.store(&snapshot(first_channel)).await.unwrap();
    let second = snapshots.store(&snapshot(second_channel)).await.unwrap();

    assert!(matches!(first, StoredSnapshot::Created(_)));
    assert!(matches!(second, StoredSnapshot::Created(_)));
    assert_ne!(first.id(), second.id());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_current_participants_are_in_a_channel(pool: PgPool) {
    let channel_id = insert_channel(&pool).await;
    let snapshots = PgMailSnapshots::new(pool);

    assert!(
        snapshots
            .is_participant(channel_id, &user(ADA))
            .await
            .unwrap()
    );
    assert!(
        snapshots
            .is_participant(channel_id, &user(GRACE))
            .await
            .unwrap()
    );
    assert!(
        !snapshots
            .is_participant(channel_id, &user(EVE))
            .await
            .unwrap()
    );
    assert!(
        !snapshots
            .is_participant(Uuid::now_v7(), &user(ADA))
            .await
            .unwrap()
    );
}
