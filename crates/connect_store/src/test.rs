//! Reads NULL columns back through every store query shape. sqlx can infer a
//! column on the nullable side of a join as NOT NULL; a query macro reading
//! one into an `Option` then compiles and fails at run time on the first NULL.

use chrono::{Duration, Utc};
use connect_accounts::domain::{AccountRepository as _, Period, UsageKind};
use connect_admin::domain::ports::AdminStore as _;
use connect_connections::domain::{
    Envelope, Repository as _,
    funnel::{FunnelEvent, FunnelStep},
    oauth::{
        API_KEY_ISSUER, OAuthClientRecord, OAuthRepository as _, OAuthState, Session, TakenState,
    },
};
use connect_core::domain::Grant;
use connect_registry::ClientRegistration;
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

fn sealed() -> Envelope {
    Envelope {
        ciphertext: vec![1, 2, 3],
        nonce: vec![0; 12],
        encrypted_data_key: vec![4, 5, 6],
        kms_key_id: "test-key".into(),
        encryption_version: 1,
        access_token_expires_at: None,
        refresh_by: None,
    }
}

fn consent(customer_id: Uuid, state: &str, app_id: &str) -> OAuthState {
    let now = Utc::now();
    OAuthState {
        state: state.into(),
        customer_id,
        user_id: "user-a".into(),
        app_id: app_id.into(),
        redirect_url: "https://customer.example/done".into(),
        client_id: "client-a".into(),
        issuer: "https://vendor.example".into(),
        kind: ClientRegistration::Dcr,
        verifier: sealed(),
        expires_at: now + Duration::hours(1),
        traceparent: None,
        tenant: None,
        session_token: None,
        created_at: now,
    }
}

/// An OAuth client without a secret, a session and a consent state without
/// a tenant, trace or session token, a vendor account without its own
/// connection URL, and an API-key grant with no client, kind, expiry or
/// refresh-by, through every OAuth read.
#[tokio::test]
async fn oauth_reads_clients_without_secrets_and_states_without_tenant() {
    let database = TestDatabase::new().await;
    let repository = PostgresRepository::new(database.pool().clone());
    let key = repository.create_customer("Customer").await.unwrap();
    let customer = repository.authenticate(&key).await.unwrap();

    let mut lock = repository
        .lock_client(
            "https://vendor.example",
            "https://connect.example/cb",
            "read",
        )
        .await
        .unwrap();
    assert!(lock.get().await.unwrap().is_none());
    lock.upsert(OAuthClientRecord {
        id: "client-a".into(),
        secret: None,
    })
    .await
    .unwrap();
    assert!(lock.get().await.unwrap().unwrap().secret.is_none());
    lock.commit().await.unwrap();
    let (redirect_uri, client) = repository
        .get_client("https://vendor.example", "client-a")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(redirect_uri, "https://connect.example/cb");
    assert_eq!(client.id, "client-a");
    assert!(client.secret.is_none());

    repository
        .create_session(&Session {
            token: "session-a".into(),
            customer_id: customer,
            user_id: "user-a".into(),
            app_id: "notion".into(),
            redirect_url: "https://customer.example/done".into(),
            expires_at: Utc::now() + Duration::hours(1),
            traceparent: None,
            tenant: None,
        })
        .await
        .unwrap();
    let session = repository.get_session("session-a").await.unwrap().unwrap();
    assert_eq!(session.traceparent, None);
    assert_eq!(session.tenant, None);

    repository
        .save_state(&consent(customer, "state-a", "notion"))
        .await
        .unwrap();
    let Some(TakenState::Valid(state)) = repository.take_state("state-a").await.unwrap() else {
        panic!("a fresh state is valid");
    };
    assert_eq!(
        (state.traceparent, state.tenant, state.session_token),
        (None, None, None)
    );
    let Some(TakenState::Reused(state)) = repository.take_state("state-a").await.unwrap() else {
        panic!("a taken state is reused");
    };
    assert_eq!(
        (state.traceparent, state.tenant, state.session_token),
        (None, None, None)
    );

    // A consent through a shared client names the vendor account but no
    // connection URL of its own.
    let state = OAuthState {
        tenant: Some("workspace-a".into()),
        ..consent(customer, "state-b", "notion")
    };
    let grant = Grant {
        access_token: "access".into(),
        refresh_token: None,
        token_type: "Bearer".into(),
        expires_at: None,
        scopes: vec!["read".into()],
        refresh_by: None,
    };
    let mut pending = repository.lock_connection(&state).await.unwrap();
    pending.save(&state, &grant, &sealed()).await.unwrap();
    pending.commit().await.unwrap();
    let tenant = repository
        .tenant(customer, "user-a", "notion")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(tenant.tenant, "workspace-a");
    assert_eq!(tenant.mcp_url, None);
    let locked = repository
        .lock_grant(customer, "user-a", "notion")
        .await
        .unwrap()
        .unwrap();
    let record = locked.record();
    assert_eq!(record.stored.envelope.access_token_expires_at, None);
    assert_eq!(record.stored.envelope.refresh_by, None);
    assert_eq!(record.client_id.as_deref(), Some("client-a"));
    drop(locked);

    let state = consent(customer, "state-c", "notion:api");
    let mut pending = repository.lock_connection(&state).await.unwrap();
    let connection_id = pending.id();
    pending
        .save_api_key(&state, "notion:api", connection_id, &sealed())
        .await
        .unwrap();
    pending.commit().await.unwrap();
    let locked = repository
        .lock_grant(customer, "user-a", "notion:api")
        .await
        .unwrap()
        .unwrap();
    let record = locked.record();
    assert_eq!(record.stored.connection_id, connection_id);
    assert_eq!(record.issuer.as_deref(), Some(API_KEY_ISSUER));
    assert_eq!(record.client_id, None);
    assert!(record.kind.is_none());
    assert_eq!(record.stored.envelope.access_token_expires_at, None);
    assert_eq!(record.stored.envelope.refresh_by, None);
}

/// A disconnect of an API-key grant with no OAuth client, kind, expiry or
/// vendor account, while another user of the same app has no vendor account
/// either: unknown counts as the same vendor user.
#[tokio::test]
async fn deleted_grants_without_vendor_account() {
    let database = TestDatabase::new().await;
    let repository = PostgresRepository::new(database.pool().clone());
    let key = repository.create_customer("Customer").await.unwrap();
    let customer = repository.authenticate(&key).await.unwrap();
    let state = consent(customer, "state-a", "notion");
    let mut pending = repository.lock_connection(&state).await.unwrap();
    let connection_id = pending.id();
    pending
        .save_api_key(&state, "notion", connection_id, &sealed())
        .await
        .unwrap();
    pending.commit().await.unwrap();
    seed_connection(database.pool(), customer, "user-b", "notion").await;

    let deleted = repository
        .delete_connection(customer, "user-a", "notion", &["notion".into()])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(deleted.len(), 1);
    let grant = &deleted[0];
    assert_eq!(grant.connection_id, connection_id);
    assert_eq!(grant.envelope.access_token_expires_at, None);
    assert_eq!(grant.issuer.as_deref(), Some(API_KEY_ISSUER));
    assert_eq!(grant.client_id, None);
    assert!(grant.kind.is_none());
    assert!(!grant.client_shared);
    assert!(grant.account_shared);
    assert!(
        repository
            .delete_connection(customer, "user-a", "notion", &["notion".into()])
            .await
            .unwrap()
            .is_none()
    );
}
