//! Reads NULL columns back through every store query shape. sqlx can infer a
//! column on the nullable side of a join as NOT NULL; a query macro reading
//! one into an `Option` then compiles and fails at run time on the first NULL.

use chrono::{Duration, Utc};
use connect_accounts::domain::{AccountRepository as _, Period, UsageKind};
use connect_admin::domain::ports::AdminStore as _;
use connect_connections::domain::{
    Repository as _,
    funnel::{FunnelEvent, FunnelStep},
};
use uuid::Uuid;

use crate::test_support::{TestDatabase, seed_connection};
use crate::{PgAdminStore, PostgresRepository};

/// A connection with no `<app>:api` row, no grant, no issuer and no re-auth
/// reason, through `list`, `list_customer_connections` and `list_users`.
#[tokio::test]
async fn listings_read_connections_without_api_rows_or_grants() {
    let database = TestDatabase::new().await;
    let repository = PostgresRepository::new(database.pool().clone());
    let key = repository.create_customer("Customer").await.unwrap();
    let customer = repository.authenticate(&key).await.unwrap();
    seed_connection(database.pool(), customer, "user-a", "notion").await;

    let connections = repository.list(customer, "user-a").await.unwrap();
    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].reauth_reason, None);
    assert_eq!(connections[0].api_leg.issuer, None);
    assert!(connections[0].api_leg.api_row.is_none());

    let listed = repository
        .list_customer_connections(customer, 10, None, None, None)
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].access_token_expires_at, None);
    assert_eq!(listed[0].reauth_reason, None);
    assert_eq!(listed[0].api_leg.issuer, None);
    assert!(listed[0].api_leg.api_row.is_none());

    let users = repository
        .list_users(customer, 10, None, None, None)
        .await
        .unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].external_user_id, "user-a");
    let connection = &users[0].connections[0];
    assert_eq!(connection.access_token_expires_at, None);
    assert_eq!(connection.reauth_reason, None);
    assert!(connection.api_leg.api_row.is_none());
}

/// A customer with no account email or named key, through the account and
/// admin reads, and a connection without a grant on the admin users page.
#[tokio::test]
async fn account_and_admin_reads_with_nothing_set() {
    let database = TestDatabase::new().await;
    let repository = PostgresRepository::new(database.pool().clone());
    let admin = PgAdminStore::new(database.pool().clone());

    let key = repository.create_customer("Customer").await.unwrap();
    let customer = repository.authenticate(&key).await.unwrap();
    let period = Period::containing(Utc::now());

    let customers = repository.customers(Some(customer), period).await.unwrap();
    assert_eq!(customers.len(), 1);
    let row = &customers[0];
    assert_eq!(row.billing_email, None);
    assert_eq!((row.active_keys, row.active_users, row.requests), (1, 0, 0));

    let keys = repository.keys(customer).await.unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].name, None);
    assert_eq!(keys[0].revoked_at, None);
    let key_id = keys[0].id;
    repository
        .record_usage(customer, key_id, UsageKind::ApiRequest, None)
        .await
        .unwrap();
    let usage = repository.usage(customer, period).await.unwrap();
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0].name, None);

    let month = admin.customer_month().await.unwrap();
    assert_eq!(month.len(), 1);
    assert_eq!((month[0].active_keys, month[0].active_users), (1, 0));
    let totals = admin.totals().await.unwrap();
    assert_eq!(
        (totals.customers, totals.users, totals.connections),
        (1, 0, 0)
    );

    seed_connection(database.pool(), customer, "user-a", "notion").await;
    let users = admin.users(None, None, None, 10, 0).await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].reauth_reason, None);
    assert_eq!(users[0].token_expires_at, None);
}

/// A funnel step with no detail, workspace or connection.
#[tokio::test]
async fn funnel_rows_without_details() {
    let database = TestDatabase::new().await;
    let repository = PostgresRepository::new(database.pool().clone());
    let key = repository.create_customer("Customer").await.unwrap();
    let customer = repository.authenticate(&key).await.unwrap();
    repository
        .insert_funnel_event(&FunnelEvent {
            attempt: "attempt-1",
            customer_id: customer,
            user_id: "user-a",
            app_id: "notion",
            step: FunnelStep::Started,
            detail: None,
            workspace_id: None,
            connection_id: None,
        })
        .await
        .unwrap();
    let now = Utc::now();
    let rows = repository
        .select_funnel_rows(
            "notion",
            None,
            now - Duration::hours(1),
            now + Duration::hours(1),
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].detail, None);
    assert_eq!(rows[0].workspace_id, None);
    assert_eq!(rows[0].connection_id, None);
    assert!(!rows[0].connected_now);
    assert_eq!(
        repository
            .select_funnel_rows(
                "notion",
                Some(Uuid::now_v7()),
                now - Duration::hours(1),
                now
            )
            .await
            .unwrap()
            .len(),
        0
    );
}
