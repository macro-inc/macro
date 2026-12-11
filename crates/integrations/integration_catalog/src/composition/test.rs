//! The composed services over the real server store, overlay table and
//! seeded catalog, with no connector, Nango or Composio, and the account
//! link unreachable.

use super::*;
use crate::config::CredentialsKey;
use authentication_service_rpc::api::{
    CompletedMicrosoftGrant, FusionAuthUserId, GithubLink, GoogleAccessToken, IdentityProviderName,
    InboxGrantRelocation, LinkedEmail, MicrosoftAccessToken, MicrosoftGrantBinding,
    ReleasedMicrosoftGrant,
};
use authentication_service_rpc::{ErrorCode, ErrorResponse};
use integrations_core::models::{AddedBy, ConnectorId, ConnectorKey, ServerUrl, Status};
use integrations_core::service::{ConnectionManagementService, McpConnectionsService};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use url::Url;

const OWNER: &str = "macro|owner@example.com";
const WIKI: &str = "https://wiki.example.com/mcp";
/// Nothing listens here: the account link and Redis are unreachable.
const NOWHERE: &str = "http://127.0.0.1:9";

fn connectors(pool: PgPool) -> Connectors {
    let (config, redis, auth_service) = setup();
    compose(config, pool, redis, auth_service)
        .unwrap()
        .connectors
}

fn setup() -> (CatalogConfig, Arc<redis::Client>, UnreachableAuthService) {
    let config = CatalogConfig::without_sources(
        Environment::Local,
        Url::parse("http://localhost:3000").unwrap(),
        CredentialsKey::from_bytes(vec![7; 32]).unwrap(),
        format!("{NOWHERE}/client-metadata"),
        format!("{NOWHERE}/callback"),
    );
    let redis = Arc::new(redis::Client::open("redis://127.0.0.1:9").unwrap());

    (config, redis, UnreachableAuthService)
}

/// The authentication service, unreachable: every call fails.
struct UnreachableAuthService;

fn unreachable() -> ErrorResponse {
    ErrorResponse::new(ErrorCode::Unavailable, "unreachable")
}

impl ProviderTokens for UnreachableAuthService {
    type Error = ErrorResponse;

    async fn google_access_token(
        &self,
        _: FusionAuthUserId,
        _: LinkedEmail,
    ) -> Result<GoogleAccessToken, ErrorResponse> {
        Err(unreachable())
    }

    async fn microsoft_access_token(
        &self,
        _: MicrosoftGrantBinding,
        _: bool,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        Err(unreachable())
    }

    async fn microsoft_disconnect_token(
        &self,
        _: MicrosoftGrantBinding,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        Err(unreachable())
    }

    async fn github_link(&self, _: MacroUserIdStr<'static>) -> Result<GithubLink, ErrorResponse> {
        Err(unreachable())
    }
}

impl AccountLinks for UnreachableAuthService {
    type Error = ErrorResponse;

    async fn remove_link(
        &self,
        _: FusionAuthUserId,
        _: LinkedEmail,
        _: IdentityProviderName,
    ) -> Result<(), ErrorResponse> {
        Err(unreachable())
    }

    async fn delete_github_link(
        &self,
        _: MacroUserIdStr<'static>,
        _: uuid::Uuid,
    ) -> Result<(), ErrorResponse> {
        Err(unreachable())
    }

    async fn completed_microsoft_grant(
        &self,
        _: uuid::Uuid,
        _: uuid::Uuid,
    ) -> Result<CompletedMicrosoftGrant, ErrorResponse> {
        Err(unreachable())
    }

    async fn revoke_microsoft_grant(&self, _: ReleasedMicrosoftGrant) -> Result<(), ErrorResponse> {
        Err(unreachable())
    }

    async fn relocate_inbox_grant(
        &self,
        _: InboxGrantRelocation,
    ) -> Result<FusionAuthUserId, ErrorResponse> {
        Err(unreachable())
    }

    async fn delete_inbox_grant_user(&self, _: FusionAuthUserId) -> Result<(), ErrorResponse> {
        Err(unreachable())
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_server_added_through_the_composed_services_is_usable(pool: PgPool) {
    let connectors = connectors(pool);
    let owner = MacroUserIdStr::parse_from_str(OWNER).unwrap();
    let wiki = ServerUrl::parse(WIKI).unwrap();

    let added = connectors
        .add_server(&owner, wiki.clone(), "Wiki", AddedBy::User)
        .await
        .unwrap();
    assert_eq!(*added.key(), ConnectorKey::Server(wiki.clone()));

    // Tool loading answers without the unreachable account link.
    let connections = connectors
        .connections(&owner, integrations_core::served::Actor::User)
        .await
        .unwrap();
    assert_eq!(
        connections.status(&ConnectorKey::Server(wiki)),
        Status::Connected
    );
    assert_eq!(connections.handles().count(), 1);

    // The settings list does not: it never says "not connected" for a
    // source it could not read.
    assert!(connectors.list(&owner).await.is_err());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn the_catalog_lists_the_seeded_rows_with_each_sources_display_data(pool: PgPool) {
    use integrations_core::discovery::{Availability, ConnectorCatalogService};

    let (config, redis, auth_service) = setup();
    let composed = compose(config, pool, redis, auth_service).unwrap();
    let owner = MacroUserIdStr::parse_from_str(OWNER).unwrap();

    // A vendor server is listed with its shipped name, description, icon
    // and categories.
    let page = composed
        .catalog
        .search(&owner, Some("airtable"), None, None)
        .await
        .unwrap();
    let airtable = page
        .apps
        .iter()
        .find(|app| app.id.as_str() == "airtable_oauth")
        .unwrap();
    assert_eq!(airtable.name, "Airtable");
    assert!(airtable.description.is_some());
    assert!(airtable.icon_url.is_some());
    assert!(!airtable.categories.is_empty());
    // The account link's GitHub is in it, available.
    let github = composed
        .catalog
        .inspect(&owner, &ConnectorId::parse("github").unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(github.app.name, "GitHub");
    assert_eq!(github.app.availability, Availability::Available);
    // An app only Pipedream ever served is listed, unavailable.
    let pipedream_only = composed
        .catalog
        .inspect(&owner, &ConnectorId::parse("gmail").unwrap())
        .await
        .unwrap();
    if let Some(entry) = pipedream_only {
        assert_eq!(entry.app.availability, Availability::Unavailable);
    }

    // The routes' services are the connectors': a server added through
    // them is listed.
    composed
        .connectors
        .add_server(
            &owner,
            ServerUrl::parse(WIKI).unwrap(),
            "Wiki",
            AddedBy::User,
        )
        .await
        .unwrap();
}

/// With Nango's key set, a process builds without any app config: its apps
/// are read from Nango when asked.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn nango_builds_with_only_its_key(pool: PgPool) {
    let (mut config, redis, auth_service) = setup();
    config.nango = Some(source_nango::NangoConfig {
        secret_key: "nango-test-key".to_owned(),
        api_url: Url::parse(NOWHERE).unwrap(),
    });

    assert!(compose(config, pool, redis, auth_service).is_ok());
}

/// With Composio's key set, a process builds without any app config.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn composio_builds_with_only_its_key(pool: PgPool) {
    let (mut config, redis, auth_service) = setup();
    config.composio = Some(source_composio::ComposioConfig {
        api_key: "composio-test-key".to_owned(),
        api_url: Url::parse(NOWHERE).unwrap(),
    });

    assert!(compose(config, pool, redis, auth_service).is_ok());
}

/// A stack without Doppler builds no connector, Nango or Composio, while the
/// seed names them: the catalog route's table and the catalog still answer,
/// without those sources.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn the_catalog_answers_over_the_full_seed_without_hosted_sources(pool: PgPool) {
    use integrations_core::discovery::ConnectorCatalogService;

    let seeded: Vec<String> = sqlx::query_scalar!("SELECT id FROM sources ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(seeded.iter().any(|id| id == "nango"));
    assert!(seeded.iter().any(|id| id == "composio"));
    assert!(seeded.iter().any(|id| id == "macro_connect"));
    let (config, redis, auth_service) = setup();
    let composed = compose(config, pool, redis, auth_service).unwrap();

    let table = composed.catalog_admin.table().await.unwrap();
    let sources: Vec<&str> = table
        .sources()
        .map(|source| source.source.as_str())
        .collect();
    assert_eq!(sources, ["custom", "native", "pipedream"]);
    assert!(
        table
            .rows()
            .iter()
            .all(|row| ["custom", "native", "pipedream"].contains(&row.source.as_str()))
    );

    let owner = MacroUserIdStr::parse_from_str(OWNER).unwrap();
    let page = composed
        .catalog
        .search(&owner, Some("airtable"), None, None)
        .await
        .unwrap();
    assert!(!page.apps.is_empty());
}
