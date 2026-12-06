use std::collections::HashMap;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_kms::{FakeKms, KmsCall, KmsOperation};

use super::*;

const CODE_CMK: &str = "arn:aws:kms:us-east-1:123456789012:key/mcp-oauth";

fn store(pool: PgPool) -> PostgresAuthStore {
    PostgresAuthStore::new(pool, Arc::new(FakeKms::new()), CODE_CMK.parse().unwrap())
}

fn registered_client(client_id: &str) -> RegisteredClient {
    RegisteredClient {
        client_id: client_id.to_owned(),
        client_name: "test-client".to_owned(),
        redirect_uris: vec!["http://127.0.0.1:51000/oauth/callback".to_owned()],
    }
}

fn binding(client_id: &str, grant_id: &str) -> RefreshTokenBinding {
    RefreshTokenBinding {
        client_id: client_id.to_owned(),
        grant_id: grant_id.to_owned(),
    }
}

fn issued_code(client_id: &str) -> IssuedAuthorizationCode {
    IssuedAuthorizationCode {
        client_id: client_id.to_owned(),
        access_token: AccessToken::from("upstream-access-token"),
        refresh_token: RefreshToken::from("upstream-refresh-token"),
        code_challenge: "challenge".to_owned(),
        redirect_uri: "http://127.0.0.1:51000/oauth/callback".to_owned(),
        access_token_expires_at: SystemTime::UNIX_EPOCH + Duration::from_secs(4_000_000_000),
    }
}

async fn client_expires_at(pool: &PgPool, client_id: &str) -> DateTime<Utc> {
    sqlx::query_scalar!(
        "SELECT expires_at FROM mcp_oauth_clients WHERE client_id = $1",
        client_id
    )
    .fetch_one(pool)
    .await
    .expect("registration row")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_registration_is_found_until_it_expires(pool: PgPool) {
    let store = store(pool);
    store
        .insert_client(&registered_client("live"))
        .await
        .expect("insert");
    store
        .import_client(&registered_client("lapsed"), Duration::ZERO)
        .await
        .expect("import");

    let found = store
        .find_client("live")
        .await
        .expect("lookup")
        .expect("live client");
    assert_eq!(found.client_name, "test-client");
    assert_eq!(
        found.redirect_uris,
        ["http://127.0.0.1:51000/oauth/callback"]
    );
    assert!(store.find_client("lapsed").await.expect("lookup").is_none());
    assert!(
        store
            .find_client("unknown")
            .await
            .expect("lookup")
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn finding_a_registration_extends_it(pool: PgPool) {
    let store = store(pool.clone());
    store
        .import_client(&registered_client("client"), Duration::from_secs(60))
        .await
        .expect("import");
    let before = client_expires_at(&pool, "client").await;

    store
        .find_client("client")
        .await
        .expect("lookup")
        .expect("client");

    let after = client_expires_at(&pool, "client").await;
    assert!(
        after > before + chrono::Duration::days(89),
        "a used registration should get a fresh 90-day window"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_import_never_replaces_an_existing_row(pool: PgPool) {
    let store = store(pool);
    store
        .bind("digest", &binding("current-client", "current-grant"))
        .await
        .expect("bind");

    store
        .import_binding(
            "digest",
            &binding("stale-client", "stale-grant"),
            Duration::from_secs(60),
        )
        .await
        .expect("import");

    assert_eq!(
        store.binding("digest").await.expect("lookup"),
        Some(binding("current-client", "current-grant"))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_binding_follows_bind_rebind_and_unbind(pool: PgPool) {
    let store = store(pool);
    store
        .bind("digest", &binding("client-a", "grant-a"))
        .await
        .expect("bind");
    store
        .bind("digest", &binding("client-b", "grant-b"))
        .await
        .expect("rebind");
    assert_eq!(
        store.binding("digest").await.expect("lookup"),
        Some(binding("client-b", "grant-b"))
    );

    store.unbind("digest").await.expect("unbind");
    assert!(store.binding("digest").await.expect("lookup").is_none());

    store
        .import_binding("lapsed", &binding("client-a", "grant-a"), Duration::ZERO)
        .await
        .expect("import");
    assert!(store.binding("lapsed").await.expect("lookup").is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_revoked_grant_stays_revoked_until_it_expires(pool: PgPool) {
    let store = store(pool);
    assert!(!store.is_grant_revoked("grant").await.expect("lookup"));

    store.revoke_grant("grant").await.expect("revoke");
    store.revoke_grant("grant").await.expect("revoke again");
    assert!(store.is_grant_revoked("grant").await.expect("lookup"));
    assert!(!store.is_grant_revoked("other").await.expect("lookup"));

    store
        .import_revoked_grant("lapsed", Duration::ZERO)
        .await
        .expect("import");
    assert!(!store.is_grant_revoked("lapsed").await.expect("lookup"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pending_authorization_is_taken_once(pool: PgPool) {
    let store = store(pool);
    store
        .insert_pending(
            "session",
            PendingAuthorization {
                client_id: "client".to_owned(),
                code_challenge: "challenge".to_owned(),
                client_state: "state".to_owned(),
                client_redirect_uri: "http://127.0.0.1:51000/oauth/callback".to_owned(),
                browser_binding_digest: Some("binding-digest".to_owned()),
                delivery: CodeDelivery::Manual,
            },
        )
        .await
        .expect("insert");

    let found = store
        .find_pending("session")
        .await
        .expect("find")
        .expect("reading a flow leaves it pending");
    assert_eq!(found.delivery, CodeDelivery::Manual);

    let pending = store
        .take_pending("session")
        .await
        .expect("take")
        .expect("pending");
    assert_eq!(pending.client_state, "state");
    assert_eq!(pending.delivery, CodeDelivery::Manual);
    assert_eq!(
        pending.browser_binding_digest.as_deref(),
        Some("binding-digest")
    );
    assert!(store.take_pending("session").await.expect("take").is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_issued_code_redeems_once_for_its_tokens(pool: PgPool) {
    let store = store(pool);
    store
        .insert_issued("broker-code", issued_code("client"))
        .await
        .expect("insert");

    let issued = store
        .take_issued("broker-code")
        .await
        .expect("take")
        .expect("issued code");
    assert_eq!(issued.client_id, "client");
    assert_eq!(issued.access_token.as_str(), "upstream-access-token");
    assert_eq!(issued.refresh_token.as_str(), "upstream-refresh-token");
    assert_eq!(issued.redirect_uri, "http://127.0.0.1:51000/oauth/callback");
    assert_eq!(
        issued.access_token_expires_at,
        SystemTime::UNIX_EPOCH + Duration::from_secs(4_000_000_000)
    );
    assert!(
        store
            .take_issued("broker-code")
            .await
            .expect("take")
            .is_none()
    );
}

/// The compatibility gate: the exact `Encrypt` and `Decrypt` parameters the
/// hand-written store sent before `macro_kms`, copied from its
/// `encryption_context`. Codes issued before the deploy redeem only while
/// this map is byte-for-byte the same.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_issued_code_is_encrypted_and_decrypted_with_the_context_existing_rows_carry(
    pool: PgPool,
) {
    let kms = Arc::new(FakeKms::new());
    let store = PostgresAuthStore::new(pool, kms.clone(), CODE_CMK.parse().unwrap());

    store
        .insert_issued("broker-code", issued_code("mcp-client-1"))
        .await
        .unwrap();
    store.take_issued("broker-code").await.unwrap().unwrap();

    let context = HashMap::from([
        (
            "macro:purpose".to_owned(),
            "mcp-oauth-authorization-code".to_owned(),
        ),
        ("macro:encryption-version".to_owned(), "1".to_owned()),
        (
            // base64url, unpadded, of sha256("broker-code").
            "macro:code-digest".to_owned(),
            "4fn9bbpQyzRFDg3cHp4xkNrtgoe4PpOvafZqGMWJj2w".to_owned(),
        ),
        ("macro:client-id".to_owned(), "mcp-client-1".to_owned()),
    ]);
    assert_eq!(
        kms.calls(),
        vec![
            KmsCall {
                operation: KmsOperation::Encrypt,
                key_id: CODE_CMK.to_owned(),
                encryption_context: context.clone(),
            },
            // Decrypt names the key the row recorded, as before.
            KmsCall {
                operation: KmsOperation::Decrypt,
                key_id: CODE_CMK.to_owned(),
                encryption_context: context,
            },
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn tokens_over_the_kms_limit_are_refused_before_kms(pool: PgPool) {
    let kms = Arc::new(FakeKms::new());
    let store = PostgresAuthStore::new(pool, kms.clone(), CODE_CMK.parse().unwrap());
    let issued = IssuedAuthorizationCode {
        access_token: AccessToken::from("a".repeat(4096)),
        ..issued_code("client")
    };

    assert!(store.insert_issued("broker-code", issued).await.is_err());
    assert_eq!(kms.calls(), vec![]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_code_from_an_unknown_scheme_is_refused_without_calling_kms(pool: PgPool) {
    let kms = Arc::new(FakeKms::new());
    let store = PostgresAuthStore::new(pool.clone(), kms.clone(), CODE_CMK.parse().unwrap());
    store
        .insert_issued("broker-code", issued_code("client"))
        .await
        .unwrap();
    sqlx::query!("UPDATE mcp_oauth_authorization_codes SET encryption_version = 2")
        .execute(&pool)
        .await
        .unwrap();

    assert!(store.take_issued("broker-code").await.is_err());
    assert_eq!(
        kms.calls().len(),
        1,
        "only the insert's encrypt reached KMS"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_issued_code_row_holds_neither_the_code_nor_the_tokens(pool: PgPool) {
    let store = store(pool.clone());
    store
        .insert_issued("broker-code", issued_code("client"))
        .await
        .expect("insert");

    let row =
        sqlx::query!("SELECT code_digest, tokens_ciphertext FROM mcp_oauth_authorization_codes")
            .fetch_one(&pool)
            .await
            .expect("row");
    assert_ne!(row.code_digest, "broker-code");
    let ciphertext = String::from_utf8_lossy(&row.tokens_ciphertext);
    assert!(!ciphertext.contains("upstream-access-token"));
    assert!(!ciphertext.contains("upstream-refresh-token"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn tokens_moved_to_another_client_do_not_decrypt(pool: PgPool) {
    let store = store(pool.clone());
    store
        .insert_issued("broker-code", issued_code("client"))
        .await
        .expect("insert");
    sqlx::query!("UPDATE mcp_oauth_authorization_codes SET client_id = 'attacker'")
        .execute(&pool)
        .await
        .expect("tamper");

    assert!(store.take_issued("broker-code").await.is_err());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn cleanup_deletes_only_expired_rows(pool: PgPool) {
    let store = store(pool.clone());
    store
        .insert_client(&registered_client("live"))
        .await
        .expect("insert");
    store
        .import_client(&registered_client("lapsed"), Duration::ZERO)
        .await
        .expect("import");
    store
        .bind("live", &binding("live", "live"))
        .await
        .expect("bind");
    store
        .import_binding("lapsed", &binding("lapsed", "lapsed"), Duration::ZERO)
        .await
        .expect("import");

    store.cleanup_expired().await.expect("cleanup");

    let clients = sqlx::query_scalar!("SELECT client_id FROM mcp_oauth_clients")
        .fetch_all(&pool)
        .await
        .expect("clients");
    let bindings =
        sqlx::query_scalar!("SELECT refresh_token_digest FROM mcp_oauth_refresh_token_bindings")
            .fetch_all(&pool)
            .await
            .expect("bindings");
    assert_eq!(clients, ["live"]);
    assert_eq!(bindings, ["live"]);
}

/// What the hand-written store sent KMS before `macro_kms`, built from the
/// literal map it used, standing in for that code during a deploy where both run.
fn old_store_context() -> EncryptionContext {
    EncryptionContext::unmigrated(
        Purpose::new("mcp-oauth-authorization-code"),
        SchemeVersion::new(1),
        HashMap::from([
            (
                "macro:purpose".to_owned(),
                "mcp-oauth-authorization-code".to_owned(),
            ),
            ("macro:encryption-version".to_owned(), "1".to_owned()),
            (
                "macro:code-digest".to_owned(),
                "4fn9bbpQyzRFDg3cHp4xkNrtgoe4PpOvafZqGMWJj2w".to_owned(),
            ),
            ("macro:client-id".to_owned(), "mcp-client-1".to_owned()),
        ]),
        None,
    )
    .unwrap()
}

/// Mid-deploy, old and new code redeem each other's codes: a code sealed here
/// opens under the old store's context, and one the old store sealed redeems here.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn codes_issued_by_the_old_store_and_this_one_redeem_both_ways(pool: PgPool) {
    let kms = Arc::new(FakeKms::new());
    let key_id: KmsKeyId = CODE_CMK.parse().unwrap();
    let store = PostgresAuthStore::new(pool.clone(), kms.clone(), key_id.clone());
    store
        .insert_issued("broker-code", issued_code("mcp-client-1"))
        .await
        .unwrap();
    let digest = "4fn9bbpQyzRFDg3cHp4xkNrtgoe4PpOvafZqGMWJj2w";
    let stored = sqlx::query_scalar!(
        "SELECT tokens_ciphertext FROM mcp_oauth_authorization_codes WHERE code_digest = $1",
        digest,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    // The old store reads the new row.
    let tokens = kms
        .decrypt(
            &key_id,
            &KmsCiphertext::for_tests(stored),
            &old_store_context(),
        )
        .await
        .unwrap();

    // The old store writes the row: the same tokens under its context, and this store redeems it.
    let (old_ciphertext, _) = kms
        .encrypt(&key_id, &old_store_context(), &tokens)
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE mcp_oauth_authorization_codes SET tokens_ciphertext = $2 WHERE code_digest = $1",
        digest,
        old_ciphertext.as_bytes(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let redeemed = store.take_issued("broker-code").await.unwrap().unwrap();
    assert_eq!(redeemed.client_id, "mcp-client-1");
}
