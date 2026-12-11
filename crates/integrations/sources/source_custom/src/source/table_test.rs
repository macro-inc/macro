//! The custom source over the real `mcp_servers` table.

use crate::source::CustomSource;
use integrations_core::models::ConnectorId;
use integrations_core::models::{ConnectorKey, ServerUrl};
use integrations_core::source::{ConnectionChange, RemoveMode, Source};
use integrations_outbound::guarded_http::{AddressPolicy, McpHttp};
use integrations_outbound::mcp_servers::models::AesKey;
use integrations_outbound::mcp_servers::models::{
    GITHUB_MCP_SERVER_URL, MacroUserIdStr, McpServerRecord, StoredCredentials,
};
use integrations_outbound::mcp_servers::pg_server_repo::PgServerRepo;
use integrations_outbound::mcp_servers::store::{McpServerStore, OAuthClient, PendingSignIn};
use integrations_outbound::overlays::{FakeOverlays, Overlays};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use oauth2::basic::BasicTokenType;
use oauth2::{AccessToken, StandardTokenResponse, TokenResponse as _};
use rmcp::transport::auth::VendorExtraTokenFields;
use sqlx::PgPool;
use std::sync::Arc;

const OWNER: &str = "macro|owner@example.com";
const WIKI: &str = "https://wiki.example.com/mcp";
const LINEAR: &str = "https://mcp.linear.app/mcp";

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

/// Never asked to sign in: the source tests below only read and change rows.
struct NoOAuth;

impl OAuthClient for NoOAuth {
    async fn start_authorization(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _server_url: &str,
        _server_name: &str,
    ) -> anyhow::Result<String> {
        anyhow::bail!("not used")
    }

    async fn pending_sign_in(&self, _state: &str) -> anyhow::Result<Option<PendingSignIn>> {
        anyhow::bail!("not used")
    }

    async fn exchange_authorization_code(
        &self,
        _code: &str,
        _state: &str,
    ) -> anyhow::Result<McpServerRecord> {
        anyhow::bail!("not used")
    }
}

/// The custom source over the real table: each row is its normalized
/// address, GitHub's row and rows at a built-in address are left to the
/// native source, and a change lands on the row in its stored spelling.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn the_custom_source_reads_and_changes_the_table(pool: PgPool) {
    let repo = Arc::new(PgServerRepo::new(pool, key(7)));
    repo.save(&record(OWNER, &format!("{WIKI}/"), Some(granted("token"))))
        .await
        .unwrap();
    repo.save(&record(OWNER, GITHUB_MCP_SERVER_URL, None))
        .await
        .unwrap();
    repo.save(&record(OWNER, LINEAR, Some(granted("linear"))))
        .await
        .unwrap();
    let source = CustomSource::new(
        repo.clone(),
        Arc::new(NoOAuth),
        McpHttp::new(AddressPolicy::AnyAddress).unwrap(),
        Arc::new(FakeOverlays(Overlays::new([(
            ConnectorId::parse("linear").unwrap(),
            ServerUrl::parse(LINEAR).unwrap(),
        )]))),
    );
    let wiki = ConnectorKey::Server(ServerUrl::parse(WIKI).unwrap());

    let connections = source.connections(&user(OWNER)).await.unwrap();
    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].key, wiki);
    assert_eq!(
        connections[0].grant,
        integrations_core::ports::GrantState::Working
    );

    source
        .update(&user(OWNER), &wiki, &ConnectionChange::Enabled(false))
        .await
        .unwrap();
    let stored = repo
        .load(&user(OWNER), &format!("{WIKI}/"))
        .await
        .unwrap()
        .unwrap();
    assert!(!stored.enabled);
    assert_eq!(token(&stored).as_deref(), Some("token"));

    source
        .remove(&user(OWNER), &wiki, RemoveMode::MustRevoke)
        .await
        .unwrap();
    let mut left: Vec<_> = repo
        .list(&user(OWNER))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.url)
        .collect();
    left.sort();
    assert_eq!(left, [GITHUB_MCP_SERVER_URL, LINEAR]);
}
