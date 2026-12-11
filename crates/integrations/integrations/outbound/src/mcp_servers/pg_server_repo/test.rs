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
