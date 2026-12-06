use super::*;
use std::sync::Arc;

use crate::test_support::TestDatabase;
use base64::engine::general_purpose::STANDARD;
use connect_connections::domain::oauth::OAuthRepository as _;
use connect_connections::{
    domain::GrantCipher as _,
    outbound::cipher::{EnvelopeCipher, LocalKeyWrapper},
};
use connect_core::domain::Grant;

fn cipher() -> EnvelopeCipher {
    EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([9_u8; 32])).unwrap(),
    ))
}

#[tokio::test]
async fn grant_cipher_round_trips_and_rejects_tampering_or_wrong_owner() {
    let cipher = cipher();
    let customer = Uuid::now_v7();
    let connection = Uuid::now_v7();
    let grant = Grant {
        access_token: "access-secret".into(),
        refresh_token: Some("refresh-secret".into()),
        token_type: "Bearer".into(),
        expires_at: Some(Utc::now() + chrono::Duration::hours(1)),
        scopes: vec!["read".into()],
        refresh_by: None,
    };
    assert!(!format!("{grant:?}").contains("access-secret"));
    assert!(!format!("{grant:?}").contains("refresh-secret"));
    let mut envelope = cipher.seal(customer, connection, &grant).await.unwrap();
    let opened = cipher.open(customer, connection, &envelope).await.unwrap();
    assert_eq!(opened.access_token, "access-secret");
    assert_eq!(opened.refresh_token.as_deref(), Some("refresh-secret"));
    assert!(
        cipher
            .open(Uuid::now_v7(), connection, &envelope)
            .await
            .is_err()
    );
    assert!(
        cipher
            .open(customer, Uuid::now_v7(), &envelope)
            .await
            .is_err()
    );
    envelope.ciphertext[0] ^= 1;
    assert!(cipher.open(customer, connection, &envelope).await.is_err());
}

#[tokio::test]
async fn repository_queries_are_customer_scoped() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let repository = PostgresRepository::new(pool);
    let owner_key = repository.create_customer("Owner").await.unwrap();
    assert!(!format!("{owner_key:?}").contains(owner_key.as_str()));
    let other_key = repository.create_customer("Other").await.unwrap();
    let owner = repository.authenticate(&owner_key).await.unwrap();
    let other = repository.authenticate(&other_key).await.unwrap();
    assert!(matches!(
        repository.authenticate("ck_bad_secret").await,
        Err(Error::InvalidKey)
    ));
    let id = Uuid::now_v7();
    let grant = Grant {
        access_token: "access".into(),
        refresh_token: None,
        token_type: "Bearer".into(),
        expires_at: None,
        scopes: vec!["read".into()],
        refresh_by: None,
    };
    let envelope = cipher().seal(owner, id, &grant).await.unwrap();
    repository
        .insert_connection(id, owner, "user-a", "notion", &grant.scopes, &envelope)
        .await
        .unwrap();
    assert_eq!(repository.list(owner, "user-a").await.unwrap().len(), 1);
    assert!(repository.list(other, "user-a").await.unwrap().is_empty());
    assert!(
        repository
            .grant(other, "user-a", "notion")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repository
            .grant(owner, "user-a", "notion")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        repository
            .delete_connection(other, "user-a", "notion", &[])
            .await
            .unwrap()
            .is_none()
    );
    let deleted = repository
        .delete_connection(owner, "user-a", "notion", &[])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(deleted.len(), 1);
    assert!(!deleted[0].client_shared);
    assert!(
        repository
            .grant(owner, "user-a", "notion")
            .await
            .unwrap()
            .is_none()
    );
}

/// Privacy policy: disconnecting deletes the connection's record, so nothing
/// the user left with that app outlives it: the vendor account they named,
/// their own vendor app, their connect sessions and consent states. Another
/// app's rows, another user's, and the monthly usage row stay.
#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn disconnect_deletes_everything_the_user_left_with_the_app() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let repository = PostgresRepository::new(pool.clone());
    let key = repository.create_customer("Owner").await.unwrap();
    let owner = repository.authenticate(&key).await.unwrap();
    let grant = Grant {
        access_token: "access".into(),
        refresh_token: None,
        token_type: "Bearer".into(),
        expires_at: None,
        scopes: vec!["read".into()],
        refresh_by: None,
    };
    for (user, app) in [
        ("user-a", "zendesk"),
        ("user-a", "notion"),
        ("user-b", "zendesk"),
    ] {
        let id = Uuid::now_v7();
        let envelope = cipher().seal(owner, id, &grant).await.unwrap();
        repository
            .insert_connection(id, owner, user, app, &grant.scopes, &envelope)
            .await
            .unwrap();
        sqlx::query("INSERT INTO connection_tenants (customer_id, external_user_id, app_id, tenant) VALUES ($1, $2, $3, 'acme')")
            .bind(owner).bind(user).bind(app).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO customer_app_clients (customer_id, external_user_id, app_id, client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key, secret_kms_key_id, secret_encryption_version) VALUES ($1, $2, $3, 'their-app', '\\x00', '\\x000000000000000000000000', '\\x00', 'local', 1)")
            .bind(owner).bind(user).bind(app).execute(&pool).await.unwrap();
        for (session, expires) in [("live", "1 hour"), ("expired", "-1 hour")] {
            let token = format!("{session}-{user}-{app}");
            sqlx::query("INSERT INTO connect_sessions (token, customer_id, external_user_id, app_id, redirect_url, expires_at) VALUES ($1, $2, $3, $4, 'https://example.com', now() + $5::interval)")
                .bind(&token).bind(owner).bind(user).bind(app).bind(expires).execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO oauth_states (state, customer_id, external_user_id, app_id, redirect_url, client_id, issuer, registration_kind, verifier_ciphertext, verifier_nonce, verifier_encrypted_data_key, verifier_kms_key_id, verifier_encryption_version, expires_at, session_token) VALUES ($1, $2, $3, $4, 'https://example.com', 'client', 'https://issuer', 'dcr', '\\x00', '\\x000000000000000000000000', '\\x00', 'local', 1, now() + $5::interval, $1)")
                .bind(&token).bind(owner).bind(user).bind(app).bind(expires).execute(&pool).await.unwrap();
        }
    }
    sqlx::query("INSERT INTO usage_users (customer_id, period, external_user_id) VALUES ($1, date_trunc('month', now())::date, 'user-a')")
        .bind(owner).execute(&pool).await.unwrap();

    repository
        .delete_connection(owner, "user-a", "zendesk", &[])
        .await
        .unwrap()
        .unwrap();

    for table in [
        "connections",
        "connection_tenants",
        "customer_app_clients",
        "connect_sessions",
        "oauth_states",
    ] {
        let left: Vec<(String, String)> = sqlx::query_as(&format!(
            "SELECT external_user_id, app_id FROM {table} WHERE customer_id = $1 ORDER BY 1, 2"
        ))
        .bind(owner)
        .fetch_all(&pool)
        .await
        .unwrap();
        let rows_per_pair = match table {
            "connect_sessions" | "oauth_states" => 2,
            _ => 1,
        };
        let expected: Vec<(String, String)> = [("user-a", "notion"), ("user-b", "zendesk")]
            .into_iter()
            .flat_map(|(user, app)| {
                std::iter::repeat_n((user.to_owned(), app.to_owned()), rows_per_pair)
            })
            .collect();
        assert_eq!(left, expected, "{table}");
    }
    let usage: i64 = sqlx::query_scalar("SELECT count(*) FROM usage_users WHERE customer_id = $1")
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(usage, 1, "the month's usage row is the customer's bill");
}

/// The digest the migration backfills Slack's `team:user` with is the one a
/// consent stores, so a backfilled row and a new one compare equal.
#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn the_migrations_account_digest_is_the_consents() {
    let database = TestDatabase::new().await;
    let digest: String =
        sqlx::query_scalar("SELECT encode(sha256(convert_to('T1:U1', 'UTF8')), 'hex')")
            .fetch_one(database.pool())
            .await
            .unwrap();
    assert_eq!(
        digest,
        connect_connections::domain::oauth::account_digest("T1:U1")
    );
}

/// Where one revoke kills the vendor user's whole grant (Slack's one token
/// per Slack user, app and workspace; Google's whole project), a disconnect
/// leaves it while anyone's live connection in the revocation group is the
/// same vendor user, or one Connect can't tell. 2026-11-18 a throwaway dev
/// Slack disconnect revoked connect@'s Slack grant on dev and prod.
#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn a_whole_grant_stays_while_anyone_live_is_the_same_vendor_user() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    let repository = PostgresRepository::new(pool.clone());
    let first = repository
        .authenticate(&repository.create_customer("First").await.unwrap())
        .await
        .unwrap();
    let second = repository
        .authenticate(&repository.create_customer("Second").await.unwrap())
        .await
        .unwrap();
    let grant = Grant {
        access_token: "shared".into(),
        refresh_token: None,
        token_type: "Bearer".into(),
        expires_at: None,
        scopes: vec!["read".into()],
        refresh_by: None,
    };
    let insert = |customer: Uuid,
                  user: &'static str,
                  app: &'static str,
                  account: Option<&'static str>,
                  status: &'static str| {
        let (repository, pool, grant) = (&repository, &pool, &grant);
        async move {
            let id = Uuid::now_v7();
            let envelope = cipher().seal(customer, id, grant).await.unwrap();
            repository
                .insert_connection(id, customer, user, app, &grant.scopes, &envelope)
                .await
                .unwrap();
            sqlx::query("UPDATE connections SET oauth_client_id = $2, vendor_account = $3, status = $4 WHERE id = $1")
                .bind(id)
                .bind(format!("client-{app}"))
                .bind(account.map(connect_connections::domain::oauth::account_digest))
                .bind(status)
                .execute(pool)
                .await
                .unwrap();
        }
    };
    let google = ["gmail".to_owned(), "google_drive".to_owned()];
    let shared = |customer: Uuid, user: &'static str, app: &'static str, group: &[String]| {
        let (repository, group) = (&repository, group.to_vec());
        async move {
            let deleted = repository
                .delete_connection(customer, user, app, &group)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(deleted.len(), 1);
            deleted[0].account_shared
        }
    };

    // The same Google user under another customer, on another Google app:
    // one project, one grant.
    insert(first, "throwaway", "google_drive", Some("sub-1"), "active").await;
    insert(second, "connect", "gmail", Some("sub-1"), "active").await;
    insert(first, "alone", "google_drive", Some("sub-2"), "active").await;
    // Outside the group the same vendor user holds nothing of Google's.
    insert(first, "elsewhere", "notion", Some("sub-3"), "active").await;
    insert(first, "lonely", "google_drive", Some("sub-3"), "active").await;
    // A dead connection holds nothing.
    insert(second, "dead", "gmail", Some("sub-4"), "needs_reauth").await;
    insert(first, "revived", "google_drive", Some("sub-4"), "active").await;
    assert!(shared(first, "throwaway", "google_drive", &google).await);
    assert!(!shared(first, "alone", "google_drive", &google).await);
    assert!(!shared(first, "lonely", "google_drive", &google).await);
    assert!(!shared(first, "revived", "google_drive", &google).await);
    // The last holder revokes.
    assert!(!shared(second, "connect", "gmail", &google).await);
    // An app that only revokes tokens has no group.
    assert!(!shared(first, "elsewhere", "notion", &[]).await);

    // Slack: a Slack user Connect never learned (no bot row from before it
    // kept one) counts as anyone, on either side.
    let slack = ["slack".to_owned()];
    insert(first, "known", "slack", Some("T1:U1"), "active").await;
    insert(second, "unknown", "slack", None, "active").await;
    assert!(shared(first, "known", "slack", &slack).await);
    insert(first, "known", "slack", Some("T1:U1"), "active").await;
    insert(first, "other", "slack", Some("T1:U2"), "active").await;
    assert!(shared(second, "unknown", "slack", &slack).await);
    assert!(!shared(first, "known", "slack", &slack).await);
    assert!(!shared(first, "other", "slack", &slack).await);
}
