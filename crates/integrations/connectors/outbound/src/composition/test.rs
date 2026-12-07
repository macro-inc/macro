//! The composed services over the real native store and overlay table, with
//! the account link unreachable.

use super::*;
use connectors_core::models::{AddedBy, ConnectorKey, ServerUrl, Status};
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

fn setup() -> (ConnectorsConfig, Arc<redis::Client>, AuthServiceClient) {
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
        feature_flags: None,
        connector_service: None,
        connector_service_local_rollout: false,
    };
    let redis = Arc::new(redis::Client::open("redis://127.0.0.1:9").unwrap());
    let auth_service = AuthServiceClient::new("internal-key".to_owned(), NOWHERE.to_owned());

    (config, redis, auth_service)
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
    use connectors_core::discovery::ConnectorCatalogService;
    use connectors_core::sign_in::ServerSignInService;

    let (config, redis, auth_service) = setup();
    let composed = compose(config, pool, redis, auth_service).unwrap();
    let owner = MacroUserIdStr::parse_from_str(OWNER).unwrap();

    // Without a hosted catalog the catalog is empty, not an error.
    let page = composed
        .catalog
        .search(&owner, Some("linear"), None, None)
        .await
        .unwrap();
    assert!(page.apps.is_empty());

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

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_local_rollout_is_refused_outside_a_local_stack(pool: PgPool) {
    let (config, redis, auth_service) = setup();
    let deployed = ConnectorsConfig {
        environment: Environment::Develop,
        connector_service_local_rollout: true,
        ..config
    };

    assert!(compose(deployed, pool, redis, auth_service).is_err());
}

fn local_key_service(audience: &str) -> (ConnectorServiceConfig, connector_token::PublicKey) {
    let pair = connector_token::generate_keypair().unwrap();
    let config = ConnectorServiceConfig {
        signing: ConnectorTokenSigning::Pem {
            kid: "local".to_owned(),
            key: pair.private_pem.to_string(),
        },
        issuer: "authentication-service-local.example.com".to_owned(),
        audience: audience.to_owned(),
        callback_origin: None,
    };
    let public = connector_token::PublicKey {
        kid: "local".to_owned(),
        pem: pair.public_pem,
    };
    (config, public)
}

/// A local stack pointed at a deployed connector service mints tokens for
/// that deployment, not its own.
#[tokio::test]
async fn tokens_carry_the_configured_audience() {
    use connectors_core::tokens::TokenSubject;
    use macro_user_id::cowlike::CowLike;

    let dev = connector_token_audience(Environment::Develop);
    let (service, public) = local_key_service(dev);
    let tokens = connector_service_tokens(&service).unwrap();
    let owner = MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned();
    let token = tokens.token(&TokenSubject::user(owner)).await.unwrap();

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let verifier = |audience| {
        connector_token::Verifier::new(&service.issuer, audience, std::slice::from_ref(&public))
            .unwrap()
    };
    let claims = verifier(dev).verify(token.expose(), now).unwrap();
    assert_eq!(claims.aud, dev);
    assert!(
        verifier(connector_token_audience(Environment::Local))
            .verify(token.expose(), now)
            .is_err()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn another_deployments_audience_is_refused_outside_a_local_stack(pool: PgPool) {
    let (config, redis, auth_service) = setup();
    let (service, _) = local_key_service(connector_token_audience(Environment::Local));
    let deployed = ConnectorsConfig {
        environment: Environment::Develop,
        connector_service: Some(service),
        ..config
    };

    let error = compose(deployed, pool, redis, auth_service)
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("CONNECTOR_TOKEN_AUDIENCE"), "{error}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_callback_origin_is_refused_outside_a_local_stack(pool: PgPool) {
    let (config, redis, auth_service) = setup();
    let (service, _) = local_key_service(connector_token_audience(Environment::Develop));
    let deployed = ConnectorsConfig {
        environment: Environment::Develop,
        connector_service: Some(ConnectorServiceConfig {
            callback_origin: Some(Url::parse("http://localhost:4123").unwrap()),
            ..service
        }),
        ..config
    };

    let error = compose(deployed, pool, redis, auth_service)
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("CONNECTOR_CALLBACK_ORIGIN"), "{error}");
}
