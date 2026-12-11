//! The source against a stand-in connector (wiremock): the OAuth exchange is
//! the client crate's, tested there; here, what Macro stores and refuses.

use super::*;
use crate::flows::Flow;
use crate::{ConnectorConfig, GrantsRepo};
use connector_client::LocalSigner;
use integrations_core::models::ConnectingFor;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;
use sqlx::PgPool;
use std::collections::HashMap as Map;
use std::sync::Mutex;
use url::Url;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const USER: &str = "macro|owner@example.com";
const OTHER: &str = "macro|other@example.com";
const CLIENT: &str = "macro-test";

fn user(id: &str) -> MacroUserIdStr<'static> {
    integrations_outbound::parse_user(id).unwrap()
}

/// Flows in memory.
#[derive(Default)]
struct MemoryFlows(Mutex<Map<String, String>>);

#[async_trait::async_trait]
impl Flows for MemoryFlows {
    async fn save(&self, state: &Secret, flow: &Flow) -> Result<(), Report> {
        self.0.lock().unwrap().insert(
            state.expose().to_owned(),
            serde_json::to_string(flow).unwrap(),
        );
        Ok(())
    }
    async fn peek(&self, state: &str) -> Result<Option<Flow>, Report> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .get(state)
            .map(|flow| serde_json::from_str(flow).unwrap()))
    }
    async fn take(&self, state: &str) -> Result<Option<Flow>, Report> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .remove(state)
            .map(|flow| serde_json::from_str(&flow).unwrap()))
    }
}

/// A stand-in connector: metadata, the catalog (Notion over MCP), PAR, and
/// tokens for the client and for grant `g1`.
async fn connector() -> MockServer {
    let server = MockServer::start().await;
    mount_connector(&server).await;
    server
}

/// The stand-in connector's routes on `server`; routes a test mounts first
/// win.
async fn mount_connector(server: &MockServer) {
    let base = server.uri();
    Mock::given(method("GET"))
        .and(path("/.well-known/oauth-authorization-server"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "pushed_authorization_request_endpoint": format!("{base}/par"),
            "token_endpoint": format!("{base}/token"),
            "revocation_endpoint": format!("{base}/revoke"),
            "grant_management_endpoint": format!("{base}/grants"),
            "jwks_uri": format!("{base}/jwks.json"),
            "connector_proxy_endpoint": format!("{base}/proxy"),
            "connector_providers_endpoint": format!("{base}/providers"),
        })))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=client_credentials"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "client-token", "token_type": "DPoP", "expires_in": 300,
        })))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "grant-token", "token_type": "DPoP", "expires_in": 300,
            "refresh_token": "refresh-g1", "grant_id": "g1",
        })))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/providers"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "notion-mcp", "name": "Notion", "icon_url": "https://public.example/icons/notion-mcp.svg?v=abc123", "scopes": [], "api": false, "mcp": ["notion"]},
            {"id": "linear", "name": "Linear", "icon_url": null, "scopes": [], "api": true, "mcp": ["linear"]},
            {"id": "slack", "name": "Slack", "icon_url": null, "scopes": [], "api": true, "mcp": ["slack"]},
            {"id": "google", "name": "Google", "icon_url": null, "scopes": [], "api": true, "mcp": ["drive", "docs", "sheets"]},
        ])))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/par"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "request_uri": "urn:ietf:params:oauth:request_uri:r1", "expires_in": 60,
        })))
        .mount(server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/grants/g1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"vendor_revoke": "revoked"})))
        .mount(server)
        .await;
}

fn source(pool: &PgPool, server: &MockServer) -> (ConnectorSource, Arc<MemoryFlows>) {
    let base = Url::parse(&server.uri()).unwrap();
    let config = ConnectorConfig {
        issuer: base.clone(),
        api_url: base,
        client_id: CLIENT.to_owned(),
        signer: Arc::new(LocalSigner::generate("test-macro").unwrap()),
        redirect_uri: Url::parse("http://localhost:3000/app/connectors/callback").unwrap(),
        grant_cipher: cipher(),
        authorize_origin: None,
    };
    let grants = GrantsRepo::new(pool.clone(), cipher());
    let flows = Arc::new(MemoryFlows::default());
    let source = ConnectorSource::new(
        Arc::new(ConnectorAccess::new(
            config,
            grants,
            integrations_outbound::redirects::VendorRedirects::new(
                integrations_outbound::guarded_http::AddressPolicy::AnyAddress,
            )
            .unwrap(),
        )),
        ConnectionsRepo::new(pool.clone()),
        flows.clone(),
    );
    (source, flows)
}

fn notion() -> ConnectorId {
    ConnectorId::parse("notion-mcp").unwrap()
}

fn app(id: &str) -> SourceAppId {
    SourceAppId::parse(id).unwrap()
}

/// Start connecting the source app `id` for `account`.
async fn connect(source: &ConnectorSource, account: &str, id: &str) -> Result<ConnectStep, Report> {
    source
        .connect(ConnectRequest {
            user: &user(account),
            target: ConnectTarget::App(&app(id)),
            connecting: ConnectingFor::Themselves,
        })
        .await
}

/// Start a Notion connect and answer the `state` it pushed.
async fn start(source: &ConnectorSource, flows: &MemoryFlows, server: &MockServer) -> String {
    let step = connect(source, USER, "notion-mcp").await.unwrap();
    let ConnectStep::OpenUrl(url) = step else {
        panic!("the connector answers a page to open");
    };
    assert_eq!(url.path(), "/authorize");
    assert!(url.query().unwrap().contains("request_uri=urn"));
    let pushed = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .rfind(|request| request.url.path() == "/par")
        .unwrap();
    let form = String::from_utf8(pushed.body).unwrap();
    assert!(form.contains("notion-mcp"), "{form}");
    assert!(form.contains("code_challenge_method=S256"));
    flows.0.lock().unwrap().keys().next().unwrap().clone()
}

/// Finish the flow `redirect` ends, as a caller who may finish flows for
/// `accounts`.
async fn finish_as(
    source: &ConnectorSource,
    redirect: &ConnectRedirect,
    accounts: &[&str],
) -> Result<Option<Finished>, Report> {
    let accounts: Vec<UserId> = accounts.iter().map(|account| user(account)).collect();
    source
        .finish(Finish::Redirect {
            redirect,
            may_finish: Some(&accounts),
        })
        .await
}

/// The user's return from the connector's pages for the source app `id`.
async fn returned(source: &ConnectorSource, id: &str) -> Result<Option<Finished>, Report> {
    source
        .finish(Finish::Returned {
            user: &user(USER),
            app: &app(id),
        })
        .await
}

/// The connection to `id` the user holds.
async fn held(source: &ConnectorSource, id: &str) -> SourceConnection<McpServer> {
    source
        .connections(&user(USER))
        .await
        .unwrap()
        .into_iter()
        .find(|connection| connection.apps.contains(&app(id)))
        .unwrap()
}

fn redirect(state: &str, iss: &str) -> ConnectRedirect {
    ConnectRedirect {
        state: state.to_owned(),
        code: Some("code-1".to_owned()),
        iss: Some(iss.to_owned()),
        error: None,
    }
}

/// The whole life of a connection through the trait: connect, finish the
/// redirect, list it, call it (the answer says who served it), turn it off
/// and rename it, count its holder, and remove it, deleting the grant at
/// the connector.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn a_connection_lives_through_the_source_trait(pool: PgPool) {
    let server = connector().await;
    let (source, flows) = source(&pool, &server);
    assert_eq!(source.info(), INFO);
    assert_eq!(source.info().id.as_str(), "macro_connect");
    assert!(!source.info().provider.third_party);

    let state = start(&source, &flows, &server).await;
    // Until the redirect comes back, the return finds nothing.
    assert!(returned(&source, "notion-mcp").await.is_err());

    let finished = finish_as(&source, &redirect(&state, &server.uri()), &[USER])
        .await
        .unwrap()
        .expect("the source started this flow");
    assert_eq!(finished.user, user(USER));
    assert_eq!(finished.key, ConnectorKey::App(notion()));
    // The redirect is spent.
    assert!(flows.peek(&state).await.unwrap().is_none());
    assert_eq!(
        returned(&source, "notion-mcp").await.unwrap(),
        Some(finished.clone())
    );

    let connection = held(&source, "notion-mcp").await;
    assert_eq!(connection.key, finished.key);
    assert_eq!(connection.id, ConnectionRef::new("g1"));
    assert_eq!(connection.apps, [app("notion-mcp")]);
    assert_eq!(connection.grant, GrantState::Working);
    assert_eq!(connection.name, "Notion");
    assert!(connection.enabled);
    assert!(connection.mcp.is_some() && connection.api.is_none());
    let upstream = connection.mcp.unwrap().upstream().await.unwrap();
    assert_eq!(
        upstream.url().as_str(),
        format!("{}/proxy/notion-mcp/mcp/notion", server.uri())
    );
    assert_eq!(upstream.served_by().connection, ConnectionRef::new("g1"));
    assert_eq!(upstream.served_by().app, app("notion-mcp"));

    assert_eq!(
        source.holders(&[app("notion-mcp")]).await.unwrap(),
        [user(USER)]
    );
    source
        .update(
            &user(USER),
            &finished.key,
            &ConnectionChange::Enabled(false),
        )
        .await
        .unwrap();
    source
        .update(
            &user(USER),
            &finished.key,
            &ConnectionChange::Name("Team Notion".to_owned()),
        )
        .await
        .unwrap();
    let connection = held(&source, "notion-mcp").await;
    assert!(!connection.enabled);
    assert_eq!(connection.name, "Team Notion");
    // Holders are enabled connections only.
    assert!(
        source
            .holders(&[app("notion-mcp")])
            .await
            .unwrap()
            .is_empty()
    );

    let removal = source
        .remove(&user(USER), &finished.key, RemoveMode::BestEffort)
        .await
        .unwrap();
    assert_eq!(removal.revocation, Some(VendorRevocation::Revoked));
    assert!(source.connections(&user(USER)).await.unwrap().is_empty());
    assert!(deleted_any(&server).await);
    let gone = source
        .update(&user(USER), &finished.key, &ConnectionChange::Enabled(true))
        .await
        .unwrap_err();
    assert!(matches!(
        gone.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::NotFound(_))
    ));
}

/// Closing an account: a grant the connector won't delete keeps its row and
/// fails, so a repeat can delete it; a person removing it loses the row
/// anyway, told the vendor may still list access.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn removing_must_revoke_keeps_a_grant_the_connector_wont_delete(pool: PgPool) {
    sqlx::query!(
        "INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id) VALUES ($1, 'linear', 'Linear', 'g-stuck')",
        USER,
    )
    .execute(&pool)
    .await
    .unwrap();
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/grants/g-stuck"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    mount_connector(&server).await;
    let (source, _) = source(&pool, &server);
    let key = ConnectorKey::App(ConnectorId::parse("linear").unwrap());

    assert!(
        source
            .remove(&user(USER), &key, RemoveMode::MustRevoke)
            .await
            .is_err()
    );
    assert_eq!(source.repo.list(&user(USER)).await.unwrap().len(), 1);

    let removal = source
        .remove(&user(USER), &key, RemoveMode::BestEffort)
        .await
        .unwrap();
    assert_eq!(removal.revocation, Some(VendorRevocation::Failed));
    assert!(source.repo.list(&user(USER)).await.unwrap().is_empty());
}

/// A redirect is redeemed only for an account the caller may finish flows
/// for, and only when it names the connector as its issuer. Another
/// caller's flow is not this source's to answer, and stays in place.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn a_redirect_is_refused_unless_it_checks_out(pool: PgPool) {
    let server = connector().await;
    let (source, flows) = source(&pool, &server);

    let state = start(&source, &flows, &server).await;
    assert_eq!(
        finish_as(&source, &redirect(&state, &server.uri()), &[OTHER])
            .await
            .unwrap(),
        None
    );
    assert!(
        flows.peek(&state).await.unwrap().is_some(),
        "a refused caller consumes nothing"
    );
    flows.0.lock().unwrap().clear();

    let state = start(&source, &flows, &server).await;
    let mixed_up = finish_as(
        &source,
        &redirect(&state, "https://elsewhere.example"),
        &[USER],
    )
    .await
    .unwrap_err();
    assert!(matches!(
        mixed_up.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::RefusedConnect(_))
    ));

    let state = start(&source, &flows, &server).await;
    let declined = ConnectRedirect {
        code: None,
        error: Some("access_denied".to_owned()),
        ..redirect(&state, &server.uri())
    };
    assert!(finish_as(&source, &declined, &[USER]).await.is_err());

    // A state no flow of this source has is not this source's.
    assert_eq!(
        finish_as(&source, &redirect("unknown", &server.uri()), &[USER])
            .await
            .unwrap(),
        None
    );

    assert!(source.connections(&user(USER)).await.unwrap().is_empty());
    let exchanged = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .any(|request| String::from_utf8_lossy(&request.body).contains("authorization_code"));
    assert!(!exchanged, "no refused redirect redeems its code");
}

/// The person managing an account finishes its connect (the account is in
/// what they may finish), and so does the public callback route, which
/// checks no caller.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn a_manager_or_the_public_callback_finishes_the_flow(pool: PgPool) {
    let server = connector().await;
    let (source, flows) = source(&pool, &server);

    let state = start(&source, &flows, &server).await;
    let finished = finish_as(&source, &redirect(&state, &server.uri()), &[OTHER, USER])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(finished.user, user(USER));

    let state = start(&source, &flows, &server).await;
    let finished = source
        .finish(Finish::Redirect {
            redirect: &redirect(&state, &server.uri()),
            may_finish: None,
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(finished.user, user(USER));
}

/// The connector connects apps, never a server added by URL.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_server_added_by_url_is_not_the_connectors(pool: PgPool) {
    let server = connector().await;
    let (source, _) = source(&pool, &server);
    let url = integrations_core::models::ServerUrl::parse("https://mcp.example.com").unwrap();
    let refused = source
        .connect(ConnectRequest {
            user: &user(USER),
            target: ConnectTarget::Server(&url),
            connecting: ConnectingFor::Themselves,
        })
        .await
        .unwrap_err();
    assert!(matches!(
        refused.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::Unsupported(ConnectorKey::Server(_)))
    ));
    let unknown = connect(&source, USER, "nothing-like-it").await.unwrap_err();
    assert!(matches!(
        unknown.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::Unsupported(_))
    ));
}

/// A connection whose grant is missing must be authorized again.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_connection_with_a_missing_grant_needs_reauthorizing(pool: PgPool) {
    sqlx::query!(
        "INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id) VALUES ($1, 'notion-mcp', 'Notion', 'notion')",
        USER,
    )
    .execute(&pool)
    .await
    .unwrap();
    let server = connector().await;
    let (source, _) = source(&pool, &server);
    let connections = source.connections(&user(USER)).await.unwrap();
    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].grant, GrantState::Dead);
}

/// A cipher over an in-memory KMS.
fn cipher() -> macro_kms::DirectCipher<std::sync::Arc<dyn macro_kms::Kms>> {
    macro_kms::DirectCipher::writer(
        std::sync::Arc::new(macro_kms::FakeKms::new()) as std::sync::Arc<dyn macro_kms::Kms>,
        macro_kms::KmsKeyId::new("alias/test".to_owned()).unwrap(),
    )
}

/// The upstream a REST `provider`'s grant `grant` gives for MCP.
async fn rest_grant_upstream(
    pool: &PgPool,
    app: &str,
    provider: &str,
) -> (MockServer, integrations_core::models::Upstream) {
    sqlx::query!(
        "INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id) VALUES ($1, $2, $2, 'g-rest')",
        USER,
        app,
    )
    .execute(pool)
    .await
    .unwrap();
    let server = connector().await;
    let (source, _) = source(pool, &server);
    source
        .access
        .grants()
        .put(
            &user(USER),
            &GrantId::parse("g-rest").unwrap(),
            provider,
            &Secret::new("rt"),
        )
        .await
        .unwrap();
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "grant-token", "token_type": "DPoP", "expires_in": 300,
        })))
        .mount(&server)
        .await;
    let connections = source.connections(&user(USER)).await.unwrap();
    assert!(connections[0].api.is_some());
    let upstream = connections[0]
        .mcp
        .as_ref()
        .unwrap()
        .upstream()
        .await
        .unwrap();
    (server, upstream)
}

/// A Linear grant reaches Linear's REST API and its MCP server: the
/// connection gives MCP too, at `/proxy/<provider>/mcp/<server>`, with no
/// `Base-Url-Override` (the proxy refuses it).
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_linear_grant_serves_linears_mcp_server_through_the_proxy(pool: PgPool) {
    let (server, upstream) = rest_grant_upstream(&pool, "linear", "linear").await;
    assert_eq!(
        upstream.url().as_str(),
        format!("{}/proxy/linear/mcp/linear", server.uri())
    );
    assert!(upstream.headers().is_empty());
    assert!(upstream.endpoints().is_empty(), "one server, one address");
    assert!(upstream.signer().is_some());
}

/// Google's grant reaches every MCP server its provider lists: the upstream
/// addresses the first and carries each, named, so the egress proxy serves
/// Docs and Sheets too, not only Drive.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_google_grant_carries_every_mcp_server_as_an_endpoint(pool: PgPool) {
    let (server, upstream) = rest_grant_upstream(&pool, "google", "google").await;
    assert_eq!(
        upstream.url().as_str(),
        format!("{}/proxy/google/mcp/drive", server.uri())
    );
    let endpoints: Vec<(String, String)> = upstream
        .endpoints()
        .iter()
        .map(|endpoint| {
            (
                endpoint.endpoint().unwrap().as_str().to_owned(),
                endpoint.url().path().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        endpoints,
        [
            ("drive".to_owned(), "/proxy/google/mcp/drive".to_owned()),
            ("docs".to_owned(), "/proxy/google/mcp/docs".to_owned()),
            ("sheets".to_owned(), "/proxy/google/mcp/sheets".to_owned()),
        ]
    );
    assert!(
        upstream
            .endpoints()
            .iter()
            .all(|endpoint| endpoint.signer().is_some())
    );
}

/// Slack's MCP server is named by the catalog and reached only through the
/// connector: Macro never learns or resolves a vendor host.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn slacks_connector_served_mcp_is_addressed_through_the_proxy(pool: PgPool) {
    let (server, upstream) = rest_grant_upstream(&pool, "slack", "slack").await;
    assert_eq!(
        upstream.url().as_str(),
        format!("{}/proxy/slack/mcp/slack", server.uri())
    );
    assert!(upstream.headers().is_empty());
}

async fn linear_grant_state(source: &ConnectorSource) -> GrantState {
    source.connections(&user(USER)).await.unwrap()[0].grant
}

/// The connector naming a grant as needing reauthorization on the proxy
/// marks it so: the app reads as needing a reconnect, not connected.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_proxy_answer_that_the_grant_needs_reauth_marks_it(pool: PgPool) {
    let (server, upstream) = rest_grant_upstream(&pool, "linear", "linear").await;
    let (source, _) = source(&pool, &server);
    assert_eq!(linear_grant_state(&source).await, GrantState::Working);

    let signer = upstream.signer().unwrap();
    // A vendor's own 409 says nothing about the grant.
    signer
        .answered(http::StatusCode::CONFLICT, &http::HeaderMap::new())
        .await;
    assert_eq!(linear_grant_state(&source).await, GrantState::Working);

    let mut headers = http::HeaderMap::new();
    headers.insert(
        "connector-error",
        http::HeaderValue::from_static("needs_reauth"),
    );
    signer.answered(http::StatusCode::CONFLICT, &headers).await;
    assert_eq!(linear_grant_state(&source).await, GrantState::Dead);
}

/// An API call the proxy refuses as needing reauthorization marks the grant.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn an_api_call_refused_as_needing_reauth_marks_the_grant(pool: PgPool) {
    let (server, _) = rest_grant_upstream(&pool, "linear", "linear").await;
    Mock::given(method("POST"))
        .and(path("/proxy/linear/api/graphql"))
        .respond_with(
            ResponseTemplate::new(409)
                .insert_header("connector-error", "needs_reauth")
                .set_body_json(json!({"NeedsReauth": "g-rest"})),
        )
        .mount(&server)
        .await;
    let (source, _) = source(&pool, &server);
    let connection = source.connections(&user(USER)).await.unwrap().remove(0);
    let refused = connection
        .api
        .unwrap()
        .call(integrations_core::models::ApiRequest {
            method: http::Method::POST,
            url: "https://api.linear.app/graphql".to_owned(),
            headers: http::HeaderMap::new(),
            body: Some(json!({"query": "{ viewer { id } }"})),
        })
        .await
        .unwrap_err();
    assert_eq!(refused.by.connection.as_str(), "g-rest");
    assert!(matches!(
        refused.value.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::NeedsReauth(_))
    ));
    assert_eq!(linear_grant_state(&source).await, GrantState::Dead);
}

/// An API call goes to `/proxy/<provider>/api/<vendor path>` with the
/// vendor's path and query as given, its host dropped, and no
/// `Base-Url-Override`; the vendor's answer comes back.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn an_api_call_goes_under_the_providers_api_path(pool: PgPool) {
    let (server, _) = rest_grant_upstream(&pool, "linear", "linear").await;
    Mock::given(method("POST"))
        .and(path("/proxy/linear/api/graphql"))
        .and(wiremock::matchers::query_param("x", "1"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-request-id", "req-1")
                .set_body_json(json!({"data": {"viewer": {"id": "u1"}}})),
        )
        .mount(&server)
        .await;
    let (source, _) = source(&pool, &server);
    let connection = source.connections(&user(USER)).await.unwrap().remove(0);
    let answer = connection
        .api
        .unwrap()
        .call(integrations_core::models::ApiRequest {
            method: http::Method::POST,
            url: "https://api.linear.app/graphql?x=1".to_owned(),
            headers: http::HeaderMap::new(),
            body: Some(json!({"query": "{ viewer { id } }"})),
        })
        .await
        .unwrap();
    assert_eq!(
        answer.by,
        integrations_core::served::ServedBy::new(
            crate::ID,
            integrations_core::serving::SourceAppId::parse("linear").unwrap(),
            integrations_core::served::ConnectionRef::new("g-rest"),
        )
        .with_upstream_request_id(Some("req-1".to_owned()))
    );
    let answer = answer.value;
    assert_eq!(answer.status, http::StatusCode::OK);
    assert!(answer.body.contains("u1"));
    let sent = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.url.path() == "/proxy/linear/api/graphql")
        .unwrap();
    assert!(!sent.headers.contains_key("base-url-override"));
    assert!(sent.headers.contains_key("dpop"));
}

/// An MCP request that failed unseen asks the connector for the grant's
/// status, and marks it when the connector says it needs reauthorizing.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_failed_mcp_request_checks_the_grant(pool: PgPool) {
    let (server, upstream) = rest_grant_upstream(&pool, "linear", "linear").await;
    Mock::given(method("GET"))
        .and(path("/grants/g-rest"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "grant_id": "g-rest", "status": "needs_reauth", "scopes": [],
            "authorization_details": [], "created_at": 1, "last_updated_at": 2,
        })))
        .mount(&server)
        .await;
    let (source, _) = source(&pool, &server);
    upstream.signer().unwrap().failed().await;
    assert_eq!(linear_grant_state(&source).await, GrantState::Dead);
}

/// A user holding a grant for Notion (in `status`) connects Notion again:
/// start the flow and answer its state.
async fn connect_again(
    pool: &PgPool,
    server: &MockServer,
    status: super::super::grants::GrantStatus,
) -> (ConnectorSource, Arc<MemoryFlows>, String) {
    connect_again_wanting(pool, server, status, None).await
}

/// [`connect_again`], after a call was refused for `wanted` scopes.
async fn connect_again_wanting(
    pool: &PgPool,
    server: &MockServer,
    status: super::super::grants::GrantStatus,
    wanted: Option<&[String]>,
) -> (ConnectorSource, Arc<MemoryFlows>, String) {
    sqlx::query!(
        "INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id) VALUES ($1, 'notion-mcp', 'Notion', 'g-old')",
        USER,
    )
    .execute(pool)
    .await
    .unwrap();
    let (source, flows) = source(pool, server);
    let old = GrantId::parse("g-old").unwrap();
    source
        .access
        .grants()
        .put(&user(USER), &old, "notion-mcp", &Secret::new("rt"))
        .await
        .unwrap();
    source
        .access
        .grants()
        .set_status(&old, status, None)
        .await
        .unwrap();
    if let Some(wanted) = wanted {
        source
            .access
            .grants()
            .want_scopes(&old, wanted)
            .await
            .unwrap();
    }
    let state = start(&source, &flows, server).await;
    (source, flows, state)
}

fn pars(requests: &[wiremock::Request]) -> Vec<String> {
    requests
        .iter()
        .filter(|request| request.url.path() == "/par")
        .map(|request| String::from_utf8_lossy(&request.body).into_owned())
        .collect()
}

async fn deleted_any(server: &MockServer) -> bool {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .any(|request| request.method == wiremock::http::Method::DELETE)
}

async fn status_of(pool: &PgPool, grant: &str) -> Option<String> {
    sqlx::query_scalar!(
        "SELECT status FROM connector_grants WHERE grant_id = $1",
        grant
    )
    .fetch_optional(pool)
    .await
    .unwrap()
}

/// Reconnecting a connection that needs reauthorizing replaces its grant:
/// the PAR names it with `replace`, and the grant keeps its id.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_reconnect_keeps_the_grant_id(pool: PgPool) {
    use super::super::grants::GrantStatus;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "grant-token", "token_type": "DPoP", "expires_in": 300,
            "refresh_token": "refresh-new", "grant_id": "g-old",
        })))
        .mount(&server)
        .await;
    mount_connector(&server).await;
    let (source, _, state) = connect_again(&pool, &server, GrantStatus::NeedsReauth).await;
    let sent = pars(&server.received_requests().await.unwrap());
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("grant_id=g-old"), "{}", sent[0]);
    assert!(sent[0].contains("grant_management_action=replace"));

    finish_as(&source, &redirect(&state, &server.uri()), &[USER])
        .await
        .unwrap()
        .unwrap();
    assert!(returned(&source, "notion-mcp").await.unwrap().is_some());
    assert_eq!(held(&source, "notion-mcp").await.grant, GrantState::Working);
    assert_eq!(status_of(&pool, "g-old").await.as_deref(), Some("active"));
    assert!(!deleted_any(&server).await);
}

/// Connecting again while the grant works is a step-up: the PAR merges the
/// scopes calls were refused for into the same grant
/// (`grant_management_action=merge`), so the provider stays one connection
/// and one grant, and the wanted scopes are cleared once it is done.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn connecting_again_over_a_working_grant_steps_it_up(pool: PgPool) {
    use super::super::grants::GrantStatus;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "grant-token", "token_type": "DPoP", "expires_in": 300,
            "refresh_token": "refresh-merged", "grant_id": "g-old",
        })))
        .mount(&server)
        .await;
    mount_connector(&server).await;
    let wanted = vec!["pages:write".to_owned()];
    let (source, _, state) =
        connect_again_wanting(&pool, &server, GrantStatus::Active, Some(&wanted)).await;
    let sent = pars(&server.received_requests().await.unwrap());
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("grant_id=g-old"), "{}", sent[0]);
    assert!(
        sent[0].contains("grant_management_action=merge"),
        "{}",
        sent[0]
    );
    let details: Vec<(String, String)> = serde_urlencoded::from_str(&sent[0]).expect("a form");
    let details = details
        .iter()
        .find(|(name, _)| name == "authorization_details")
        .map(|(_, value)| value.clone())
        .expect("authorization_details");
    let details: serde_json::Value = serde_json::from_str(&details).unwrap();
    assert_eq!(details[0]["provider"], "notion-mcp");
    assert_eq!(details[0]["scopes"], json!(["pages:write"]));

    finish_as(&source, &redirect(&state, &server.uri()), &[USER])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status_of(&pool, "g-old").await.as_deref(), Some("active"));
    let grants = source
        .access
        .grants()
        .of_user(&user(USER), &["g-old".to_owned()])
        .await
        .unwrap();
    assert!(grants[0].wanted_scopes.is_empty());
    assert!(!grants[0].wants_step_up);
    assert_eq!(source.repo.list(&user(USER)).await.unwrap().len(), 1);
    assert!(!deleted_any(&server).await);
}

/// An API call the connector refuses for a missing scope is answered as
/// needing a connect, records the scopes for the step-up, and leaves the
/// grant working for everything else.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn an_api_call_refused_for_a_missing_scope_asks_for_a_step_up(pool: PgPool) {
    let (server, _) = rest_grant_upstream(&pool, "linear", "linear").await;
    Mock::given(method("POST"))
        .and(path("/proxy/linear/api/graphql"))
        .respond_with(
            ResponseTemplate::new(403)
                .insert_header("connector-error", "missing_scope")
                .set_body_json(json!({"MissingScope": {"needed": ["write"]}})),
        )
        .mount(&server)
        .await;
    let (source, _) = source(&pool, &server);
    let connection = source.connections(&user(USER)).await.unwrap().remove(0);
    let refused = connection
        .api
        .unwrap()
        .call(integrations_core::models::ApiRequest {
            method: http::Method::POST,
            url: "https://api.linear.app/graphql".to_owned(),
            headers: http::HeaderMap::new(),
            body: Some(json!({"query": "mutation { x }"})),
        })
        .await
        .unwrap_err();
    assert!(matches!(
        refused.value.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::NeedsScope(_))
    ));
    assert_eq!(linear_grant_state(&source).await, GrantState::NeedsScope);
    let grants = source
        .access
        .grants()
        .of_user(&user(USER), &["g-rest".to_owned()])
        .await
        .unwrap();
    assert!(grants[0].wants_step_up);
    assert_eq!(grants[0].wanted_scopes, ["write"]);
}

/// Reconnecting as another vendor account than the grant's: refused, and
/// nothing is deleted; the old grant still needs reauthorizing.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn reconnecting_as_another_account_deletes_nothing(pool: PgPool) {
    use super::super::grants::GrantStatus;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(
            ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant_id"})),
        )
        .mount(&server)
        .await;
    mount_connector(&server).await;
    let (source, _, state) = connect_again(&pool, &server, GrantStatus::NeedsReauth).await;
    let refused = finish_as(&source, &redirect(&state, &server.uri()), &[USER])
        .await
        .unwrap_err();
    assert!(matches!(
        refused.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::RefusedConnect(_))
    ));
    assert!(!deleted_any(&server).await);
    assert_eq!(
        status_of(&pool, "g-old").await.as_deref(),
        Some("needs_reauth")
    );
}

/// A grant the connector no longer takes at PAR: a fresh grant is asked
/// for, and nothing is deleted.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_grant_the_connector_no_longer_takes_gets_a_fresh_one(pool: PgPool) {
    use super::super::grants::GrantStatus;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/par"))
        .and(body_string_contains("grant_management_action=replace"))
        .respond_with(
            ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant_id"})),
        )
        .mount(&server)
        .await;
    mount_connector(&server).await;
    let (source, flows, state) = connect_again(&pool, &server, GrantStatus::NeedsReauth).await;
    let sent = pars(&server.received_requests().await.unwrap());
    assert_eq!(sent.len(), 2);
    assert!(!sent[1].contains("grant_id="));
    assert!(!deleted_any(&server).await);
    assert!(
        flows
            .peek(&state)
            .await
            .unwrap()
            .unwrap()
            .replacing
            .is_none()
    );
    finish_as(&source, &redirect(&state, &server.uri()), &[USER])
        .await
        .unwrap()
        .unwrap();
    assert!(!deleted_any(&server).await);
    assert_eq!(
        status_of(&pool, "g-old").await.as_deref(),
        Some("needs_reauth")
    );
    assert_eq!(
        source.repo.list(&user(USER)).await.unwrap()[0].grant_id,
        "g1"
    );
}

/// Every app has an icon: Connect's own for its provider, used as-is, else
/// a monogram of the provider's name.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn catalog_uses_the_providers_public_icon_without_rewriting(pool: PgPool) {
    let server = connector().await;
    let (source, _) = source(&pool, &server);
    let apps = source.apps().await.unwrap();
    let notion_app = apps
        .iter()
        .find(|app| app.id.as_str() == "notion-mcp")
        .unwrap();
    assert_eq!(
        notion_app.icon.as_str(),
        "https://public.example/icons/notion-mcp.svg?v=abc123"
    );
    let linear = apps.iter().find(|app| app.id.as_str() == "linear").unwrap();
    assert_eq!(
        linear.icon,
        integrations_outbound::icons::monogram(linear.name.as_deref().unwrap())
    );
}

/// Each catalog entry carries what its provider offers: the MCP flag from
/// its MCP servers, the API flag from its REST API, so an API-only provider
/// is not shown as an MCP one.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn catalog_entries_carry_what_each_provider_offers(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/providers"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "notion-mcp", "name": "Notion", "icon_url": null, "scopes": [], "api": false, "mcp": ["notion"]},
            {"id": "notion-api", "name": "Notion API", "icon_url": null, "scopes": [], "api": true, "mcp": []},
            {"id": "linear", "name": "Linear", "icon_url": null, "scopes": [], "api": true, "mcp": ["linear"]},
            {"id": "google", "name": "Google", "icon_url": null, "scopes": [], "api": true, "mcp": ["drive", "docs", "sheets"]},
        ])))
        .mount(&server)
        .await;
    mount_connector(&server).await;
    let (source, _) = source(&pool, &server);

    let apps = source.apps().await.unwrap();
    let offers = |slug: &str| {
        let endpoints = &apps
            .iter()
            .find(|app| app.id.as_str() == slug)
            .unwrap()
            .endpoints;
        (
            endpoints.contains(&EndpointName::mcp()),
            endpoints.contains(&EndpointName::api()),
        )
    };

    assert_eq!(offers("notion-mcp"), (true, false));
    assert_eq!(offers("notion-api"), (false, true));
    assert_eq!(offers("linear"), (true, true));

    // A provider of several products names them; one of one names none.
    let products = |slug: &str| {
        apps.iter()
            .find(|app| app.id.as_str() == slug)
            .unwrap()
            .products
            .clone()
    };
    assert_eq!(products("google"), ["Drive", "Docs", "Sheets"]);
    assert!(products("linear").is_empty());
}

/// An MCP server the grant lacks the scopes for is refused when its session
/// opens; Macro reads why, records the scopes it needs, and the connection
/// then reads as needing more access (a step-up on the next connect).
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn an_mcp_server_refused_for_a_missing_scope_asks_for_a_step_up(pool: PgPool) {
    let (server, _) = rest_grant_upstream(&pool, "linear", "linear").await;
    Mock::given(method("POST"))
        .and(path("/proxy/linear/mcp/linear"))
        .respond_with(
            ResponseTemplate::new(403)
                .insert_header("connector-error", "missing_scope")
                .set_body_json(json!({"MissingScope": {"needed": ["mcp:read"]}})),
        )
        .mount(&server)
        .await;
    let (source, _) = source(&pool, &server);
    let connection = source.connections(&user(USER)).await.unwrap().remove(0);
    assert!(connection.mcp.unwrap().dial().await.is_err());

    let grants = source
        .access
        .grants()
        .of_user(&user(USER), &["g-rest".to_owned()])
        .await
        .unwrap();
    assert!(grants[0].wants_step_up);
    assert_eq!(grants[0].wanted_scopes, ["mcp:read"]);
    assert_eq!(linear_grant_state(&source).await, GrantState::NeedsScope);
}

/// A download the vendor answers with a pre-signed URL on another host (the
/// connector passes the redirect through) is followed there: the bytes come
/// back, and the storage host sees neither the grant's token nor a proof.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_download_follows_the_vendors_presigned_url_without_credentials(pool: PgPool) {
    let (server, _) = rest_grant_upstream(&pool, "linear", "linear").await;
    let storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/download.aspx"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0_u8, 159, 146, 150]))
        .mount(&storage)
        .await;
    let presigned = format!(
        "http://localhost:{}/download.aspx?tempauth=sig",
        storage.address().port()
    );
    Mock::given(method("GET"))
        .and(path("/proxy/linear/api/v1.0/me/drive/items/1/content"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", presigned.as_str()))
        .mount(&server)
        .await;
    let (source, _) = source(&pool, &server);
    let connection = source.connections(&user(USER)).await.unwrap().remove(0);
    let api = connection.api.unwrap();
    assert!(api.traits().downloads);
    assert_eq!(api.traits().identity, Some("g-rest"));

    let answer = api
        .call_bytes(
            integrations_core::models::ApiRequest {
                method: http::Method::GET,
                url: "https://graph.microsoft.com/v1.0/me/drive/items/1/content".to_owned(),
                headers: http::HeaderMap::new(),
                body: None,
            },
            1024,
        )
        .await
        .unwrap();

    assert_eq!(answer.by.source, crate::ID);
    assert_eq!(answer.by.connection.as_str(), "g-rest");
    let answer = answer.value;
    assert_eq!(answer.status, http::StatusCode::OK);
    assert_eq!(answer.body, vec![0_u8, 159, 146, 150]);
    let sent = &storage.received_requests().await.unwrap()[0];
    assert!(!sent.headers.contains_key("authorization"));
    assert!(!sent.headers.contains_key("dpop"));
}

/// A product of a provider (Google Drive, Google's `drive` server) is
/// reached through that provider, from the catalog alone.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn a_providers_product_is_reached_through_the_provider(pool: PgPool) {
    let server = connector().await;
    let (source, _) = source(&pool, &server);
    let apps = source.apps().await.unwrap();
    let listed = |id: &str| apps.iter().any(|listed| listed.id.as_str() == id);

    assert!(listed("google/drive") && listed("google/sheets"));
    assert!(!listed("google/gmail"));
    let provider = |id: &str| provider_of_product(&app(id));
    assert_eq!(provider("google/drive"), Some(app("google")));
    assert_eq!(provider("google"), None);
    assert_eq!(provider("linear"), None);
    assert_eq!(provider("google/drive/extra"), None);

    // A product connects its provider.
    connect(&source, USER, "google/drive").await.unwrap();
    let sent = pars(&server.received_requests().await.unwrap());
    let form: Vec<(String, String)> = serde_urlencoded::from_str(&sent[0]).expect("a form");
    let details = form
        .iter()
        .find(|(name, _)| name == "authorization_details")
        .map(|(_, value)| value.clone())
        .expect("authorization_details");
    let details: serde_json::Value = serde_json::from_str(&details).unwrap();
    assert_eq!(details[0]["provider"], "google");
}

/// A Drive sync's candidates include whoever holds the connector's Google,
/// the provider Google Drive is a product of.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn a_products_holders_include_its_providers(pool: PgPool) {
    sqlx::query!(
        "INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id) VALUES ($1, 'google', 'Google', 'g-google')",
        USER,
    )
    .execute(&pool)
    .await
    .unwrap();
    let server = connector().await;
    let (source, _) = source(&pool, &server);
    let holders = |apps: Vec<&str>| {
        let source = &source;
        let apps: Vec<SourceAppId> = apps.into_iter().map(app).collect();
        async move { source.holders(&apps).await.unwrap() }
    };

    assert_eq!(holders(vec!["google/drive", "google"]).await, [user(USER)]);
    assert_eq!(holders(vec!["google/drive"]).await, [user(USER)]);
    assert_eq!(holders(vec!["google"]).await, [user(USER)]);
    assert!(holders(vec!["linear"]).await.is_empty());
}

/// Reconnecting Google after a Drive call was refused for the Drive scope
/// steps the held grant up, asking for that scope.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn reconnecting_google_for_drive_asks_for_the_drive_scope(pool: PgPool) {
    use super::super::grants::GrantStatus;
    let server = connector().await;
    sqlx::query!(
        "INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id) VALUES ($1, 'google', 'Google', 'g-google')",
        USER,
    )
    .execute(&pool)
    .await
    .unwrap();
    let (source, _) = source(&pool, &server);
    let grant = GrantId::parse("g-google").unwrap();
    let grants = source.access.grants();
    grants
        .put(&user(USER), &grant, "google", &Secret::new("rt"))
        .await
        .unwrap();
    grants
        .set_status(&grant, GrantStatus::Active, None)
        .await
        .unwrap();
    let drive = "https://www.googleapis.com/auth/drive".to_owned();
    grants
        .want_scopes(&grant, std::slice::from_ref(&drive))
        .await
        .unwrap();

    connect(&source, USER, "google").await.unwrap();

    let sent = pars(&server.received_requests().await.unwrap());
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("grant_id=g-google"), "{}", sent[0]);
    assert!(sent[0].contains("grant_management_action=merge"));
    let form: Vec<(String, String)> = serde_urlencoded::from_str(&sent[0]).expect("a form");
    let details = form
        .iter()
        .find(|(name, _)| name == "authorization_details")
        .map(|(_, value)| value.clone())
        .expect("authorization_details");
    let details: serde_json::Value = serde_json::from_str(&details).unwrap();
    assert_eq!(details[0]["provider"], "google");
    assert_eq!(details[0]["scopes"], json!([drive]));
}

/// Start a connect while the connector answers PAR with `status` and `body`.
async fn start_refused(pool: &PgPool, status: u16, body: serde_json::Value) -> Report {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/par"))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(&server)
        .await;
    mount_connector(&server).await;
    let (source, _) = source(pool, &server);
    connect(&source, USER, "notion-mcp").await.unwrap_err()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_connector_refusing_the_push_is_macros_settings(pool: PgPool) {
    let refused = start_refused(&pool, 400, json!({"error": "invalid_request"})).await;

    assert!(matches!(
        refused.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::Misconfigured)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_connector_down_at_the_push_is_an_outage(pool: PgPool) {
    let down = start_refused(&pool, 503, json!({})).await;

    assert_eq!(
        down.downcast_current_context::<UpstreamError>()
            .map(|error| error.failure),
        Some(UpstreamFailure::Unavailable)
    );
}

#[test]
fn a_declined_or_stale_consent_asks_to_connect_again() {
    for code in [OAuthErrorCode::AccessDenied, OAuthErrorCode::InvalidGrant] {
        let report = client_failure(ClientError::OAuth(code));
        assert!(matches!(
            report.downcast_current_context::<SourceRefusal>(),
            Some(SourceRefusal::RefusedConnect(_))
        ));
    }
}

/// The connector's apps, read through a source over the connector at
/// `issuer`: an error when the connector can't say.
async fn apps_at(pool: &PgPool, issuer: &str) -> Result<Vec<String>, Report> {
    let base = Url::parse(issuer).unwrap();
    let config = ConnectorConfig {
        issuer: base.clone(),
        api_url: base,
        client_id: CLIENT.to_owned(),
        signer: Arc::new(LocalSigner::generate("test-macro").unwrap()),
        redirect_uri: Url::parse("http://localhost:3000/app/connectors/callback").unwrap(),
        grant_cipher: cipher(),
        authorize_origin: None,
    };
    let source = ConnectorSource::new(
        Arc::new(ConnectorAccess::new(
            config,
            GrantsRepo::new(pool.clone(), cipher()),
            integrations_outbound::redirects::VendorRedirects::new(
                integrations_outbound::guarded_http::AddressPolicy::AnyAddress,
            )
            .unwrap(),
        )),
        ConnectionsRepo::new(pool.clone()),
        Arc::new(MemoryFlows::default()),
    );
    Ok(source
        .apps()
        .await?
        .into_iter()
        .map(|listed| listed.id.as_str().to_owned())
        .collect())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_connectors_apps_are_listed_when_it_answers(pool: PgPool) {
    let server = connector().await;

    let apps = apps_at(&pool, &server.uri()).await.unwrap();

    assert!(apps.contains(&"linear".to_owned()), "{apps:?}");
    assert!(apps.contains(&"google/drive".to_owned()), "{apps:?}");
}

/// Macro's client login is refused (an unregistered signing key id).
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refused_client_login_fails_the_apps(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=client_credentials"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": "invalid_client", "error_description": "kid not in the client's JWKS",
        })))
        .mount(&server)
        .await;
    mount_connector(&server).await;

    assert!(apps_at(&pool, &server.uri()).await.is_err());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failing_providers_listing_fails_the_apps(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/providers"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    mount_connector(&server).await;

    assert!(apps_at(&pool, &server.uri()).await.is_err());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unreachable_connector_fails_the_apps(pool: PgPool) {
    // Nothing listens on port 1. (A dropped MockServer's port goes back to
    // wiremock's pool and another test's connector answers on it.)
    assert!(apps_at(&pool, "http://127.0.0.1:1").await.is_err());
}
