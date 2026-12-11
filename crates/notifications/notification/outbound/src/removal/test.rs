use entity_kind::EntityType;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use super::delete_notifications_in;

const VIEWER: &str = "macro|viewer@example.com";
const OTHER: &str = "macro|other@example.com";

async fn notify(pool: &PgPool, entity_type: &str, entity_id: &str, users: &[&str]) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO notification (id, notification_event_type, event_item_id, event_item_type, service_sender)
         VALUES ($1, 'crm_discussion', $2, $3, 'test')",
    )
    .bind(id)
    .bind(entity_id)
    .bind(entity_type)
    .execute(pool)
    .await
    .unwrap();
    for user in users {
        sqlx::query(
            "INSERT INTO user_notification (user_id, notification_id, event_item_type, event_item_id, notification_event_type)
             VALUES ($1, $2, $3, $4, 'crm_discussion')",
        )
        .bind(user)
        .bind(id)
        .bind(entity_type)
        .bind(entity_id)
        .execute(pool)
        .await
        .unwrap();
    }
    id
}

async fn left(pool: &PgPool) -> (Vec<Uuid>, Vec<(Uuid, String)>) {
    let notifications = sqlx::query_scalar("SELECT id FROM notification ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap();
    let recipients =
        sqlx::query_as("SELECT notification_id, user_id FROM user_notification ORDER BY 1, 2")
            .fetch_all(pool)
            .await
            .unwrap();
    (notifications, recipients)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn notifications_about_a_deleted_entity_go_with_every_recipients_copy(pool: PgPool) {
    let [gone, kept] = [Uuid::now_v7().to_string(), Uuid::now_v7().to_string()];
    notify(&pool, "crm_company", &gone, &[VIEWER, OTHER]).await;
    let about_kept = notify(&pool, "crm_company", &kept, &[VIEWER]).await;
    // The same id under another kind is another entity.
    let other_kind = notify(&pool, "crm_contact", &gone, &[OTHER]).await;

    let mut conn = pool.acquire().await.unwrap();
    let deleted = delete_notifications_in(
        &mut conn,
        EntityType::CrmCompany,
        std::slice::from_ref(&gone),
    )
    .await
    .unwrap();

    assert_eq!(deleted, 1);
    let (notifications, recipients) = left(&pool).await;
    let mut expected = vec![about_kept, other_kind];
    expected.sort();
    assert_eq!(notifications, expected);
    let mut expected = vec![
        (about_kept, VIEWER.to_string()),
        (other_kind, OTHER.to_string()),
    ];
    expected.sort();
    assert_eq!(recipients, expected);
}
