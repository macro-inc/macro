use macro_db_migrator::MACRO_DB_MIGRATIONS;
use message_id::MessageId;
use messages_core::{models::MessageParent, ports::MessageRepository};
use sqlx::PgPool;
use uuid::Uuid;

use super::{park_discussions_in, restore_discussions_in};
use crate::{pg_message_repo::PgMessageRepository, record_merge::MergedParent};

const USER: &str = "macro|removal-test@example.com";

async fn setup(pool: &PgPool) -> Uuid {
    let macro_user = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id)
           VALUES ($1, 'removal-test', 'removal-test@example.com', 'removal-test')"#,
        macro_user
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'removal-test@example.com', $2)"#,
        USER,
        macro_user
    )
    .execute(pool)
    .await
    .unwrap();
    let team = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'test', $2)",
        team,
        USER
    )
    .execute(pool)
    .await
    .unwrap();
    team
}

async fn company(pool: &PgPool, team: Uuid, id: Uuid) {
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, first_interaction, last_interaction) VALUES ($1, $2, now(), now())",
        id,
        team
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn message(pool: &PgPool, parent: Uuid, thread: Option<Uuid>) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, thread_id, sender_id, content)
         VALUES ($1, 'crm_company', $2, $3, $4, 'hello')",
        id,
        parent.to_string(),
        thread,
        USER
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn mention_in(pool: &PgPool, message: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO comms_entity_mentions (id, entity_type, entity_id, source_entity_type, source_entity_id)
         VALUES ($1, 'document', 'doc', 'message', $2)",
        id,
        message.to_string()
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

type Row = (Uuid, String, Option<Uuid>, Option<Uuid>, bool);

async fn messages(pool: &PgPool) -> Vec<Row> {
    sqlx::query_as(
        "SELECT id, parent_entity_type, thread_id, crm_company_message_parent_id, deleted_at IS NOT NULL
         FROM comms_messages ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn thread_types(pool: &PgPool) -> Vec<(Uuid, String)> {
    sqlx::query_as("SELECT root_id, parent_entity_type FROM comms_message_threads ORDER BY root_id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_parked_discussion_outlives_its_record_and_comes_back_with_its_ids(pool: PgPool) {
    let team = setup(&pool).await;
    let [deleted, kept] = [Uuid::now_v7(), Uuid::now_v7()];
    company(&pool, team, deleted).await;
    company(&pool, team, kept).await;
    let root = message(&pool, deleted, None).await;
    let reply = message(&pool, deleted, Some(root)).await;
    let removed_reply = message(&pool, deleted, Some(root)).await;
    sqlx::query!(
        "UPDATE comms_messages SET deleted_at = now() WHERE id = $1",
        removed_reply
    )
    .execute(&pool)
    .await
    .unwrap();
    let kept_root = message(&pool, kept, None).await;

    let mut tx = pool.begin().await.unwrap();
    let parked = park_discussions_in(&mut tx, MergedParent::CrmCompany, &[deleted])
        .await
        .unwrap();
    sqlx::query!("DELETE FROM crm_companies WHERE id = $1", deleted)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    assert_eq!(parked, 3);
    assert_eq!(
        messages(&pool).await,
        vec![
            (root, "crm_company_removed".into(), None, None, false),
            (reply, "crm_company_removed".into(), Some(root), None, false),
            (
                removed_reply,
                "crm_company_removed".into(),
                Some(root),
                None,
                true
            ),
            (kept_root, "crm_company".into(), None, Some(kept), false),
        ]
    );
    assert_eq!(
        thread_types(&pool).await,
        vec![
            (root, "crm_company_removed".into()),
            (kept_root, "crm_company".into()),
        ]
    );

    company(&pool, team, deleted).await;
    let mut tx = pool.begin().await.unwrap();
    let restored = restore_discussions_in(&mut tx, MergedParent::CrmCompany, &[deleted])
        .await
        .unwrap();
    tx.commit().await.unwrap();

    assert_eq!(restored, 3);
    assert_eq!(
        messages(&pool).await,
        vec![
            (root, "crm_company".into(), None, Some(deleted), false),
            (
                reply,
                "crm_company".into(),
                Some(root),
                Some(deleted),
                false
            ),
            (
                removed_reply,
                "crm_company".into(),
                Some(root),
                Some(deleted),
                true
            ),
            (kept_root, "crm_company".into(), None, Some(kept), false),
        ]
    );
    assert_eq!(
        thread_types(&pool).await,
        vec![
            (root, "crm_company".into()),
            (kept_root, "crm_company".into())
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_parked_message_names_no_parent(pool: PgPool) {
    let team = setup(&pool).await;
    let record = Uuid::now_v7();
    company(&pool, team, record).await;
    let root = message(&pool, record, None).await;
    let repo = PgMessageRepository::new(pool.clone());
    assert_eq!(
        repo.parent_of(MessageId::from_uuid(root)).await.unwrap(),
        Some(MessageParent::CrmCompany(record))
    );

    let mut tx = pool.begin().await.unwrap();
    park_discussions_in(&mut tx, MergedParent::CrmCompany, &[record])
        .await
        .unwrap();
    tx.commit().await.unwrap();

    assert_eq!(
        repo.parent_of(MessageId::from_uuid(root)).await.unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_a_parked_message_takes_the_mentions_inside_it(pool: PgPool) {
    let team = setup(&pool).await;
    let record = Uuid::now_v7();
    company(&pool, team, record).await;
    let root = message(&pool, record, None).await;
    let inside = mention_in(&pool, root).await;

    let mut tx = pool.begin().await.unwrap();
    park_discussions_in(&mut tx, MergedParent::CrmCompany, &[record])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    sqlx::query!("DELETE FROM comms_messages WHERE id = $1", root)
        .execute(&pool)
        .await
        .unwrap();

    let left: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM comms_entity_mentions WHERE id = $1")
            .bind(inside)
            .fetch_optional(&pool)
            .await
            .unwrap();
    assert_eq!(left, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn parking_records_without_a_discussion_changes_nothing(pool: PgPool) {
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(
        park_discussions_in(&mut tx, MergedParent::CrmContact, &[Uuid::now_v7()])
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        restore_discussions_in(&mut tx, MergedParent::CrmContact, &[])
            .await
            .unwrap(),
        0
    );
}
