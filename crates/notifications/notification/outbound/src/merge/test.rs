use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

const VIEWER: &str = "macro|viewer@example.com";
const OTHER: &str = "macro|other@example.com";

/// A notification about `entity_id`, and a recipient row for each of `users`
/// carrying its entity, as ingress writes them.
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

/// Where a notification and its recipients' copies say it is filed.
async fn filed(pool: &PgPool, id: Uuid) -> (String, Vec<String>) {
    let entity: String = sqlx::query_scalar("SELECT event_item_id FROM notification WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap();
    let copies: Vec<String> = sqlx::query_scalar(
        "SELECT event_item_id FROM user_notification WHERE notification_id = $1 ORDER BY user_id",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap();
    (entity, copies)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merged_entitys_notifications_are_filed_under_the_one_that_stays(pool: PgPool) {
    let survivor = Uuid::now_v7().to_string();
    let merged = Uuid::now_v7().to_string();
    let also_merged = Uuid::now_v7().to_string();
    let on_merged = notify(&pool, "crm_contact", &merged, &[VIEWER, OTHER]).await;
    let on_also_merged = notify(&pool, "crm_contact", &also_merged, &[VIEWER]).await;
    let on_survivor = notify(&pool, "crm_contact", &survivor, &[VIEWER]).await;
    // Another kind of entity with the same id is not the merged record.
    let same_id_other_kind = notify(&pool, "crm_company", &merged, &[VIEWER]).await;

    let mut conn = pool.acquire().await.unwrap();
    let refiled = refile_notifications_in(
        &mut conn,
        EntityType::CrmContact,
        &[merged.clone(), also_merged.clone()],
        &survivor,
    )
    .await
    .unwrap();

    let mut expected = vec![
        RefiledNotification {
            id: on_merged,
            previous: merged.clone(),
            recipients: vec![OTHER.to_string(), VIEWER.to_string()],
        },
        RefiledNotification {
            id: on_also_merged,
            previous: also_merged.clone(),
            recipients: vec![VIEWER.to_string()],
        },
    ];
    expected.sort_by_key(|refiled| refiled.id);
    assert_eq!(refiled, expected);
    assert_eq!(
        filed(&pool, on_merged).await,
        (survivor.clone(), vec![survivor.clone(), survivor.clone()])
    );
    assert_eq!(
        filed(&pool, on_also_merged).await,
        (survivor.clone(), vec![survivor.clone()])
    );
    assert_eq!(
        filed(&pool, on_survivor).await,
        (survivor.clone(), vec![survivor.clone()])
    );
    assert_eq!(
        filed(&pool, same_id_other_kind).await,
        (merged.clone(), vec![merged.clone()])
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merge_with_no_notifications_refiles_nothing(pool: PgPool) {
    let mut conn = pool.acquire().await.unwrap();
    let refiled = refile_notifications_in(
        &mut conn,
        EntityType::CrmCompany,
        &[Uuid::now_v7().to_string()],
        &Uuid::now_v7().to_string(),
    )
    .await
    .unwrap();
    assert!(refiled.is_empty());
}
