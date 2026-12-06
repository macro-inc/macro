#![expect(
    clippy::disallowed_methods,
    reason = "tests seed Connect's own database with runtime-checked queries"
)]

use sqlx::PgPool;
use uuid::Uuid;

use super::{KEPT_CALLS, PgSlackHomeStore, SHOWN_CALLS};
use crate::test_support::{TestDatabase, seed_connection, seed_customer};

async fn calls(pool: &PgPool, connection_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM tool_calls WHERE connection_id = $1")
        .bind(connection_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn records_calls_and_reads_the_newest_ten() {
    let database = TestDatabase::new().await;
    let pool = database.pool();
    let store = PgSlackHomeStore::new(pool.clone());
    let customer = seed_customer(pool, "Macro").await;
    let connection = seed_connection(pool, customer, "user-a", "slack").await;

    let state = store.home_state(customer, "user-a").await.unwrap().unwrap();
    assert_eq!(state.connection_id, connection);
    assert_eq!(state.customer_name, "Macro");
    assert!(!state.needs_reauth);
    assert!(state.calls.is_empty());

    for index in 0..12 {
        store
            .record_call(
                customer,
                "user-a",
                "slack",
                &format!("tool_{index}"),
                index % 2 == 0,
            )
            .await
            .unwrap();
    }
    let state = store.home_state(customer, "user-a").await.unwrap().unwrap();
    assert_eq!(state.calls.len() as i64, SHOWN_CALLS);
    assert_eq!(state.calls[0].tool, "tool_11");
    assert!(!state.calls[0].ok);
    assert_eq!(state.calls[1].tool, "tool_10");
    assert!(state.calls[1].ok);
    assert_eq!(state.calls[9].tool, "tool_2");

    sqlx::query("UPDATE connections SET status = 'needs_reauth' WHERE id = $1")
        .bind(connection)
        .execute(pool)
        .await
        .unwrap();
    assert!(
        store
            .home_state(customer, "user-a")
            .await
            .unwrap()
            .unwrap()
            .needs_reauth
    );
}

#[tokio::test]
async fn keeps_fifty_calls_per_connection() {
    let database = TestDatabase::new().await;
    let pool = database.pool();
    let store = PgSlackHomeStore::new(pool.clone());
    let customer = seed_customer(pool, "Macro").await;
    let slack = seed_connection(pool, customer, "user-a", "slack").await;
    let drive = seed_connection(pool, customer, "user-a", "google_drive").await;
    store
        .record_call(customer, "user-a", "google_drive", "get_file", true)
        .await
        .unwrap();
    for index in 0..KEPT_CALLS + 5 {
        store
            .record_call(customer, "user-a", "slack", &format!("tool_{index}"), true)
            .await
            .unwrap();
    }
    assert_eq!(calls(pool, slack).await, KEPT_CALLS);
    assert_eq!(calls(pool, drive).await, 1);
    let oldest: String = sqlx::query_scalar(
        "SELECT tool FROM tool_calls WHERE connection_id = $1 ORDER BY id LIMIT 1",
    )
    .bind(slack)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(oldest, "tool_5");
}

#[tokio::test]
async fn without_a_connection_nothing_is_recorded() {
    let database = TestDatabase::new().await;
    let pool = database.pool();
    let store = PgSlackHomeStore::new(pool.clone());
    let customer = seed_customer(pool, "Macro").await;
    store
        .record_call(customer, "nobody", "slack", "send_message", true)
        .await
        .unwrap();
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM tool_calls")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(total, 0);
    assert_eq!(store.home_state(customer, "nobody").await.unwrap(), None);
}

#[tokio::test]
async fn links_rotate_and_go_with_the_connection() {
    let database = TestDatabase::new().await;
    let pool = database.pool();
    let store = PgSlackHomeStore::new(pool.clone());
    let customer = seed_customer(pool, "Macro").await;
    let connection = seed_connection(pool, customer, "user-a", "slack").await;
    store
        .record_call(customer, "user-a", "slack", "send_message", true)
        .await
        .unwrap();

    store.set_link(connection, &[1; 32]).await.unwrap();
    let linked = store.linked_connection(&[1; 32]).await.unwrap().unwrap();
    assert_eq!(linked.customer_id, customer);
    assert_eq!(linked.customer_name, "Macro");
    assert_eq!(linked.external_user_id, "user-a");

    store.set_link(connection, &[2; 32]).await.unwrap();
    assert_eq!(store.linked_connection(&[1; 32]).await.unwrap(), None);
    assert!(store.linked_connection(&[2; 32]).await.unwrap().is_some());

    sqlx::query("DELETE FROM connections WHERE id = $1")
        .bind(connection)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(store.linked_connection(&[2; 32]).await.unwrap(), None);
    assert_eq!(calls(pool, connection).await, 0);
    assert_eq!(
        store.customer_name(customer).await.unwrap().as_deref(),
        Some("Macro")
    );
}
