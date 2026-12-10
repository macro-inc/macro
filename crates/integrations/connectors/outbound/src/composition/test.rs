//! The composed services over the real native store and overlay table, with
//! Pipedream unconfigured and the account link unreachable.

use super::*;
use authentication_service_rpc::api::{
    CompletedMicrosoftGrant, FusionAuthUserId, GithubLink, GoogleAccessToken, IdentityProviderName,
    InboxGrantRelocation, LinkedEmail, MicrosoftAccessToken, MicrosoftGrantBinding,
    ReleasedMicrosoftGrant,
};
use authentication_service_rpc::{ErrorCode, ErrorResponse};
use connectors_core::models::{AddedBy, ConnectorId, ConnectorKey, ServerUrl, Status};
use connectors_core::service::{ConnectionManagementService, McpConnectionsService};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;

const OWNER: &str = "macro|owner@example.com";
const WIKI: &str = "https://wiki.example.com/mcp";
/// Nothing listens here: the account link and Redis are unreachable.
const NOWHERE: &str = "http://127.0.0.1:9";

fn connectors(pool: PgPool) -> Connectors {
    let (config, redis, auth_service) = setup();
    build(config, pool, redis, auth_service).unwrap()
}

fn setup() -> (ConnectorsConfig, Arc<redis::Client>, UnreachableAuthService) {
    let config = ConnectorsConfig {
        environment: Environment::Local,
        app_origin: Url::parse("http://localhost:3000").unwrap(),
        mcp_credentials_key: AesKey::try_from(vec![7; 32]).unwrap(),
        mcp_oauth_client: OAuthClientMetadata::new(
            format!("{NOWHERE}/client-metadata"),
            format!("{NOWHERE}/callback"),
        ),
        #[cfg(feature = "providers")]
        mcp_pre_registered: PreRegisteredProviders::empty(),
        pipedream: None,
        nango: None,
        composio: None,
        connector: None,
        feature_flags: None,
        connect_v2_local_rollout: false,
        nango_local_rollout: false,
        composio_local_rollout: false,
        client_jwks: None,
    };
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
    fixtures(path = "../../fixtures", scripts("users"))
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
    let connections = connectors.connections(&owner).await.unwrap();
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
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn the_routes_get_a_catalog_and_sign_ins_over_the_same_services(pool: PgPool) {
    use connectors_core::discovery::{Availability, ConnectorCatalogService};
    use connectors_core::sign_in::ServerSignInService;

    let (config, redis, auth_service) = setup();
    let composed = compose(config, pool, redis, auth_service).unwrap();
    let owner = MacroUserIdStr::parse_from_str(OWNER).unwrap();

    // Without Pipedream the catalog is every app a native source connects,
    // with its shipped name, description, icon and categories.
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
    let browsed = composed
        .catalog
        .search(&owner, None, None, Some(50))
        .await
        .unwrap();
    assert_eq!(browsed.apps.len(), 50);
    assert!(browsed.next_cursor.is_some());
    // The account link's GitHub is in it, connectable; an app only Pipedream
    // served is listed from the snapshot, after every connectable app, as
    // temporarily unavailable.
    let github = composed
        .catalog
        .inspect(&owner, &ConnectorId::github())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(github.app.name, "GitHub");
    assert!(github.app.availability.is_available());
    let gmail = composed
        .catalog
        .inspect(&owner, &ConnectorId::parse("gmail").unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(gmail.app.name, "Gmail");
    assert_eq!(gmail.app.availability, Availability::TemporarilyUnavailable);
    assert!(gmail.tools.is_empty());
    assert!(
        browsed
            .apps
            .iter()
            .all(|app| app.availability.is_available())
    );
    let unavailable = composed.catalog.unavailable(&owner).await.unwrap();
    assert!(unavailable.contains(&ConnectorId::parse("gmail").unwrap()));
    assert!(!unavailable.contains(&ConnectorId::parse("airtable_oauth").unwrap()));

    assert_eq!(
        composed.sign_ins.client_metadata()["client_id"],
        format!("{NOWHERE}/client-metadata")
    );
    // An unknown state cannot be completed (Redis is unreachable here).
    assert!(
        composed
            .sign_ins
            .complete_sign_in("a-code", "a-state")
            .await
            .is_err()
    );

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
/// are read from Nango when a user on the flag asks.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn nango_builds_with_only_its_key(pool: PgPool) {
    let (mut config, redis, auth_service) = setup();
    config.nango = Some(NangoSettings {
        client: NangoConfig {
            secret_key: "nango-test-key".to_owned(),
            api_url: Url::parse(NOWHERE).unwrap(),
        },
    });

    assert!(build(config, pool, redis, auth_service).is_ok());
}

/// With Composio's key set, a process builds without any app config: its
/// apps are read from Composio when a user on the flag asks.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn composio_builds_with_only_its_key(pool: PgPool) {
    let (mut config, redis, auth_service) = setup();
    config.composio = Some(ComposioSettings {
        client: ComposioConfig {
            api_key: "composio-test-key".to_owned(),
            api_url: Url::parse(NOWHERE).unwrap(),
        },
    });

    assert!(build(config, pool, redis, auth_service).is_ok());
}

/// The local Composio rollout is refused outside a local stack.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_local_composio_rollout_is_refused_outside_local(pool: PgPool) {
    let (mut config, redis, auth_service) = setup();
    config.environment = Environment::Develop;
    config.composio_local_rollout = true;

    assert!(build(config, pool, redis, auth_service).is_err());
}
