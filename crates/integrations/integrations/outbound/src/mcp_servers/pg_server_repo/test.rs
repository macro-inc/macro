use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use oauth2::basic::BasicTokenType;
use oauth2::{AccessToken, StandardTokenResponse, TokenResponse as _};
use rmcp::transport::auth::VendorExtraTokenFields;

const OWNER: &str = "macro|owner@example.com";
const OTHER: &str = "macro|other@example.com";
const WIKI: &str = "https://wiki.example.com/mcp";

fn key(byte: u8) -> AesKey {
    AesKey::try_from(vec![byte; 32]).unwrap()
}

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn granted(token: &str) -> StoredCredentials {
    StoredCredentials::new(
        "client".to_owned(),
        Some(StandardTokenResponse::new(
            AccessToken::new(token.to_owned()),
            BasicTokenType::Bearer,
            VendorExtraTokenFields::default(),
        )),
        Vec::new(),
        None,
    )
}

fn record(owner: &str, url: &str, credentials: Option<StoredCredentials>) -> McpServerRecord {
    McpServerRecord {
        icon_url: None,
        user_id: user(owner),
        url: url.to_owned(),
        server_name: "Wiki".to_owned(),
        credentials,
        static_auth: None,
        enabled: true,
    }
}

fn token(record: &McpServerRecord) -> Option<String> {
    let token = record.credentials.as_ref()?.token_response.as_ref()?;
    Some(token.access_token().secret().to_owned())
}

async fn add_other_user(pool: &PgPool) {
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id)
         VALUES ('019a0000-0000-7000-8000-000000000012', 'other', 'other@example.com', 'other')"
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id)
           VALUES ($1, 'other@example.com', '019a0000-0000-7000-8000-000000000012')"#,
        OTHER
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Credentials round-trip through encryption, and the column never holds
/// them in the clear.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn credentials_are_stored_encrypted(pool: PgPool) {
    let repo = PgServerRepo::new(pool.clone(), key(7));
    repo.save(&record(OWNER, WIKI, Some(granted("secret-token"))))
        .await
        .unwrap();

    let loaded = repo.load(&user(OWNER), WIKI).await.unwrap().unwrap();
    assert_eq!(token(&loaded).as_deref(), Some("secret-token"));

    let stored = sqlx::query_scalar!(
        "SELECT credentials FROM mcp_servers WHERE user_id = $1 AND url = $2",
        OWNER,
        WIKI
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .unwrap();
    assert!(
        !stored
            .windows("secret-token".len())
            .any(|window| window == b"secret-token")
    );

    let wrong_key = PgServerRepo::new(pool, key(8));
    assert!(wrong_key.load(&user(OWNER), WIKI).await.is_err());
}

/// Saving a row without credentials, as adding a server again or toggling
/// it does, keeps the grant it holds.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn saving_without_credentials_keeps_the_grant(pool: PgPool) {
    let repo = PgServerRepo::new(pool, key(7));
    repo.save(&record(OWNER, WIKI, Some(granted("kept"))))
        .await
        .unwrap();

    let mut toggled = record(OWNER, WIKI, None);
    toggled.enabled = false;
    toggled.server_name = "Team wiki".to_owned();
    repo.save(&toggled).await.unwrap();

    let loaded = repo.load(&user(OWNER), WIKI).await.unwrap().unwrap();
    assert!(!loaded.enabled);
    assert_eq!(loaded.server_name, "Team wiki");
    assert_eq!(token(&loaded).as_deref(), Some("kept"));
}

/// Reads and deletes are scoped to the user and the exact stored URL.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn rows_are_scoped_to_their_user(pool: PgPool) {
    add_other_user(&pool).await;
    let repo = PgServerRepo::new(pool, key(7));
    repo.save(&record(OWNER, WIKI, None)).await.unwrap();
    repo.save(&record(OWNER, "https://b.example.com/mcp", None))
        .await
        .unwrap();
    repo.save(&record(OTHER, WIKI, None)).await.unwrap();

    let listed: Vec<_> = repo
        .list(&user(OWNER))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.url)
        .collect();
    assert_eq!(listed, [WIKI, "https://b.example.com/mcp"]);

    repo.delete(&user(OWNER), WIKI).await.unwrap();
    assert!(repo.load(&user(OWNER), WIKI).await.unwrap().is_none());
    assert!(repo.load(&user(OTHER), WIKI).await.unwrap().is_some());
}

/// Static API keys round-trip through AES-256-GCM encryption, never appear in
/// plaintext in Postgres, survive toggles/renames, clear prior OAuth grants,
/// and can be rotated or explicitly cleared.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("users"))
)]
async fn static_auth_is_encrypted_mutually_exclusive_and_rotatable(pool: PgPool) {
    let repo = PgServerRepo::new(pool.clone(), key(7));

    // Seed an OAuth grant first, then replace with a static API key.
    repo.save(&record(OWNER, WIKI, Some(granted("oauth-token"))))
        .await
        .unwrap();

    let mut keyed = record(OWNER, WIKI, None);
    keyed.static_auth = Some(StaticServerAuth::new("sk_top_secret_1", Some("X-API-Key")).unwrap());
    repo.save(&keyed).await.unwrap();

    let loaded = repo.load(&user(OWNER), WIKI).await.unwrap().unwrap();
    assert!(loaded.credentials.is_none());
    let static_auth = loaded.static_auth.as_ref().unwrap();
    assert_eq!(static_auth.api_key(), "sk_top_secret_1");
    assert_eq!(static_auth.header_name(), Some("x-api-key"));

    // Raw column must not contain plaintext key.
    let stored = sqlx::query_scalar!(
        "SELECT static_auth FROM mcp_servers WHERE user_id = $1 AND url = $2",
        OWNER,
        WIKI
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .unwrap();
    assert!(
        !stored
            .windows("sk_top_secret_1".len())
            .any(|window| window == b"sk_top_secret_1")
    );

    // Wrong AES key must fail to decrypt.
    let wrong_key = PgServerRepo::new(pool.clone(), key(9));
    assert!(wrong_key.load(&user(OWNER), WIKI).await.is_err());

    // Saving a metadata-only update (both credentials and static_auth None) keeps static_auth.
    let mut toggled = record(OWNER, WIKI, None);
    toggled.enabled = false;
    toggled.server_name = "Renamed".to_owned();
    repo.save(&toggled).await.unwrap();
    let after_toggle = repo.load(&user(OWNER), WIKI).await.unwrap().unwrap();
    assert!(!after_toggle.enabled);
    assert_eq!(after_toggle.server_name, "Renamed");
    assert_eq!(
        after_toggle.static_auth.as_ref().unwrap().api_key(),
        "sk_top_secret_1"
    );

    // Rotating the key overwrites static_auth.
    let mut rotated = record(OWNER, WIKI, None);
    rotated.static_auth = Some(StaticServerAuth::new("sk_rotated_2", None).unwrap());
    repo.save(&rotated).await.unwrap();
    let after_rotate = repo.load(&user(OWNER), WIKI).await.unwrap().unwrap();
    assert_eq!(
        after_rotate.static_auth.as_ref().unwrap().api_key(),
        "sk_rotated_2"
    );
    assert_eq!(
        after_rotate.static_auth.as_ref().unwrap().header_name(),
        None
    );

    // Explicit clear removes static_auth.
    repo.clear_static_auth(&user(OWNER), WIKI).await.unwrap();
    let after_clear = repo.load(&user(OWNER), WIKI).await.unwrap().unwrap();
    assert!(after_clear.static_auth.is_none());
}
