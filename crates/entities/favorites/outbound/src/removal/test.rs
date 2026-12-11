use entity_kind::EntityType;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use super::delete_favorites_in;

const USER_A: &str = "macro|user-a@example.com";
const USER_B: &str = "macro|user-b@example.com";

async fn insert_user(pool: &PgPool, id: &str) {
    let macro_user_id = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)"#,
    )
    .bind(macro_user_id)
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#)
        .bind(id)
        .bind(macro_user_id)
        .execute(pool)
        .await
        .unwrap();
}

async fn favorite(pool: &PgPool, user: &str, entity_type: &str, entity_id: &str) {
    sqlx::query(
        "INSERT INTO favorite (user_id, entity_type, entity_id, sort_order) VALUES ($1, $2, $3, 1)",
    )
    .bind(user)
    .bind(entity_type)
    .bind(entity_id)
    .execute(pool)
    .await
    .unwrap();
}

async fn favorites(pool: &PgPool) -> Vec<(String, String, String)> {
    sqlx::query_as("SELECT user_id, entity_type, entity_id FROM favorite ORDER BY 1, 2, 3")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_users_favorite_of_a_deleted_entity_goes_and_others_stay(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let [gone, kept] = [Uuid::now_v7().to_string(), Uuid::now_v7().to_string()];
    favorite(&pool, USER_A, "crm_company", &gone).await;
    favorite(&pool, USER_B, "crm_company", &gone).await;
    favorite(&pool, USER_A, "crm_company", &kept).await;
    // The same id under another kind is another entity.
    favorite(&pool, USER_B, "crm_contact", &gone).await;

    let mut conn = pool.acquire().await.unwrap();
    let deleted = delete_favorites_in(
        &mut conn,
        EntityType::CrmCompany,
        std::slice::from_ref(&gone),
    )
    .await
    .unwrap();

    assert_eq!(deleted, 2);
    assert_eq!(
        favorites(&pool).await,
        vec![
            (USER_A.to_string(), "crm_company".to_string(), kept),
            (USER_B.to_string(), "crm_contact".to_string(), gone),
        ]
    );
}
