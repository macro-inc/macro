use super::*;
use agent_egress_core::model::{
    AgentSessionId, McpServerSlug, ProxyBody, ProxyRequest, ProxyResponse, RepoSlug, SessionGrant,
    SessionToken, UpstreamCredential,
};
use agent_egress_core::model::{CONNECT_TOOL_NAME, EgressTarget};
use agent_egress_core::ports::{Forwarder, GithubTokens, SessionAuthority};
use agent_egress_core::service::{EgressService, EgressServiceImpl};
use bot_id::BotId;
use http::header::AUTHORIZATION;
use http::{Method, StatusCode};
use http_body_util::{BodyExt, Empty, Full};
use std::sync::Mutex;
use {connectors_outbound::fake::FakeConnection, connectors_outbound::fake::FakeConnectors};

const WIKI: &str = "https://wiki.example.com/mcp";

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")
}

fn app(slug: &str) -> McpDestination {
    McpDestination::Connected(McpServerSlug::parse(slug).expect("a valid slug"))
}

fn wiki() -> McpDestination {
    McpDestination::Custom(CustomMcpServerKey::for_url(WIKI))
}

fn apps(slugs: &[&str]) -> Selection {
    Selection::Apps(
        slugs
            .iter()
            .map(|slug| ConnectorId::parse(slug).expect("a valid slug"))
            .collect(),
    )
}

/// The owner holds Linear and the wiki server, and Datadog is in the
/// catalog but not connected.
fn connectors() -> FakeConnectors {
    FakeConnectors::new()
        .with_catalog_app("datadog")
        .with_connection(&owner(), FakeConnection::app("linear").named("Linear"))
        .with_connection(&owner(), FakeConnection::server(WIKI).named("Team wiki"))
}

fn credentials(
    fake: &FakeConnectors,
) -> ConnectorsMcpCredentials<connectors_outbound::composition::Connectors> {
    ConnectorsMcpCredentials::new(Arc::new(fake.build()))
}

async fn resolve(
    fake: &FakeConnectors,
    selection: &Selection,
    destination: &McpDestination,
) -> Result<McpResolution, EgressError> {
    credentials(fake)
        .resolve(&owner(), McpCaller::Account, selection, destination)
        .await
}

fn bearer(call: &UpstreamCall) -> Option<String> {
    match call.authorization() {
        UpstreamCredential::Bearer(token) => Some(token.as_str().to_owned()),
        _ => None,
    }
}

/// An agent given everything reaches the owner's connected app with the
/// credential the connectors service hands out for it.
#[tokio::test]
async fn a_connected_app_resolves_to_its_upstream_for_an_agent_given_everything() {
    let McpResolution::Connected(call) = resolve(&connectors(), &Selection::All, &app("linear"))
        .await
        .expect("resolved")
    else {
        panic!("a connected app resolves as connected");
    };

    assert_eq!(call.url().host_str(), Some("upstream.fake.test"));
    assert_eq!(bearer(&call).as_deref(), Some("fake-token"));
}

/// A selected list lets the agent reach the apps on it.
#[tokio::test]
async fn a_selected_app_the_owner_connected_is_permitted() {
    let resolution = resolve(&connectors(), &apps(&["linear"]), &app("linear"))
        .await
        .expect("resolved");

    assert!(matches!(resolution, McpResolution::Connected(_)));
}

/// The selected list is a permission: a connected app the agent was not
/// given is refused, not resolved against the owner's connections.
#[tokio::test]
async fn a_connected_app_outside_the_agents_list_is_refused() {
    let error = resolve(&connectors(), &apps(&["datadog"]), &app("linear"))
        .await
        .expect_err("refused");

    assert!(matches!(error, EgressError::OutOfScope), "{error:?}");
}

/// A listed app the owner cannot use yet is not refused: no source reaches
/// an app without the owner's own connection, so it resolves as not
/// connected and the proxy answers with the connect prompt. Never
/// connected, turned off and needing authorization again all read the same,
/// whichever source counts for the app.
#[tokio::test]
async fn a_listed_app_the_owner_cannot_use_resolves_as_not_connected() {
    let overlaid = || {
        connectors()
            .with_overlay("stripe", "https://mcp.stripe.com")
            .with_service_app("granola", false)
    };
    let cases = [
        (connectors(), "datadog"),
        (
            connectors().with_connection(&owner(), FakeConnection::app("datadog").disabled()),
            "datadog",
        ),
        (
            connectors().with_connection(&owner(), FakeConnection::app("datadog").needs_reauth()),
            "datadog",
        ),
        (overlaid(), "stripe"),
        (overlaid(), "granola"),
    ];
    for (fake, slug) in cases {
        let resolution = resolve(&fake, &apps(&[slug]), &app(slug))
            .await
            .expect("resolved");

        assert!(
            matches!(resolution, McpResolution::NotConnected),
            "{slug}: {resolution:?}"
        );
    }
}

/// An unconnected app outside the agent's list is refused, never addressed.
#[tokio::test]
async fn an_unconnected_app_outside_the_agents_list_is_refused() {
    let error = resolve(&connectors(), &apps(&["linear"]), &app("datadog"))
        .await
        .expect_err("refused");

    assert!(matches!(error, EgressError::OutOfScope), "{error:?}");
}

/// `slack_v2` and `slack` are one app: either slug reaches the one
/// connection.
#[tokio::test]
async fn an_aliased_slug_reaches_the_apps_connection() {
    let fake = FakeConnectors::new().with_connection(&owner(), FakeConnection::app("slack"));

    let resolution = resolve(&fake, &apps(&["slack"]), &app("slack_v2"))
        .await
        .expect("resolved");

    assert!(matches!(resolution, McpResolution::Connected(_)));
}

/// A custom server is found by the key of its address, for an agent given
/// everything.
#[tokio::test]
async fn a_custom_server_resolves_by_its_key() {
    let McpResolution::Connected(call) = resolve(&connectors(), &Selection::All, &wiki())
        .await
        .expect("resolved")
    else {
        panic!("a usable server resolves as connected");
    };

    assert_eq!(bearer(&call).as_deref(), Some("fake-token"));
}

/// An agent with a selected app list reaches no server added by URL.
#[tokio::test]
async fn a_custom_server_is_refused_to_an_agent_with_a_selected_list() {
    let error = resolve(&connectors(), &apps(&["linear"]), &wiki())
        .await
        .expect_err("refused");

    assert!(matches!(error, EgressError::OutOfScope), "{error:?}");
}

/// A key that names no usable server of the owner's has nowhere to go: one
/// never added, or one turned off.
#[tokio::test]
async fn a_custom_server_the_owner_cannot_use_is_unknown() {
    let turned_off =
        FakeConnectors::new().with_connection(&owner(), FakeConnection::server(WIKI).disabled());

    for fake in [FakeConnectors::new(), turned_off] {
        let error = resolve(&fake, &Selection::All, &wiki())
            .await
            .expect_err("refused");

        assert!(
            matches!(error, EgressError::UnknownCustomServer(_)),
            "{error:?}"
        );
    }
}

/// Macro's own server is layered on by `WithMacroMcp`; reaching here for it
/// is a wiring mistake, not a permission question.
#[tokio::test]
async fn macros_own_server_is_not_resolved_here() {
    let error = resolve(&connectors(), &Selection::All, &McpDestination::Macro)
        .await
        .expect_err("refused");

    assert!(matches!(error, EgressError::Internal(_)), "{error:?}");
}

// The egress proxy over the real connection services: what a sandbox's
// request reaches, end to end through the domain service.

/// Grants every token the session of an agent given `selection`.
struct Granting(Selection);

impl Granting {
    fn grant(&self) -> SessionGrant {
        SessionGrant {
            session: AgentSessionId::new(),
            owner: owner(),
            agent: BotId::TEST_A,
            repo: None,
            mcp_servers: Vec::new(),
            selection: self.0.clone(),
            prompter: None,
        }
    }
}

impl SessionAuthority for Granting {
    async fn authorize(&self, _token: &SessionToken) -> Result<SessionGrant, EgressError> {
        Ok(self.grant())
    }

    async fn authorize_session(
        &self,
        _session: AgentSessionId,
    ) -> Result<SessionGrant, EgressError> {
        Ok(self.grant())
    }
}

/// No git in these sessions.
struct NoGit;

impl GithubTokens for NoGit {
    async fn resolve(
        &self,
        _owner: &MacroUserIdStr<'static>,
        repo: &RepoSlug,
    ) -> Result<UpstreamCall, EgressError> {
        Err(EgressError::RepoUnavailable(repo.clone()))
    }
}

/// The request a [`Recording`] forwarder was handed, if any.
type Forwarded = Arc<Mutex<Option<http::request::Parts>>>;

/// Records the request it was handed and answers `202`.
struct Recording(Forwarded);

impl Forwarder for Recording {
    async fn forward(&self, request: ProxyRequest) -> Result<ProxyResponse, EgressError> {
        let (parts, _body) = request.into_parts();
        *self.0.lock().expect("lock") = Some(parts);
        let mut response = http::Response::new(empty());
        *response.status_mut() = StatusCode::ACCEPTED;
        Ok(response)
    }
}

fn empty() -> ProxyBody {
    Empty::new().map_err(|never| match never {}).boxed_unsync()
}

fn json(body: &str) -> ProxyRequest {
    let mut request = http::Request::new(
        Full::new(bytes::Bytes::from(body.to_owned()))
            .map_err(|never| match never {})
            .boxed_unsync(),
    );
    *request.method_mut() = Method::POST;
    request
}

async fn body_json(response: ProxyResponse) -> serde_json::Value {
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("a JSON body")
}

type Proxy = EgressServiceImpl<
    Granting,
    ConnectorsMcpCredentials<connectors_outbound::composition::Connectors>,
    NoGit,
    Recording,
>;

fn proxy(selection: Selection) -> (Proxy, Forwarded) {
    let (proxy, forwarded, _) = proxy_over(selection, &connectors());
    (proxy, forwarded)
}

/// The proxy over `fake`'s services, with the services themselves, so a
/// test can change what the owner holds while the session runs.
fn proxy_over(
    selection: Selection,
    fake: &FakeConnectors,
) -> (
    Proxy,
    Forwarded,
    Arc<connectors_outbound::composition::Connectors>,
) {
    let forwarded = Forwarded::default();
    let services = Arc::new(fake.build());
    let proxy = EgressServiceImpl::new(
        Granting(selection),
        ConnectorsMcpCredentials::new(Arc::clone(&services)),
        NoGit,
        Recording(Arc::clone(&forwarded)),
    );
    (proxy, forwarded, services)
}

async fn send(
    proxy: &Proxy,
    destination: McpDestination,
    body: &str,
) -> Result<ProxyResponse, EgressError> {
    proxy
        .proxy(
            &SessionToken::new("session-token"),
            EgressTarget::McpServer(destination),
            json(body),
        )
        .await
}

const TOOLS_CALL: &str =
    r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"search","arguments":{}}}"#;

/// A sandbox reaches an app on its agent's list with the owner's
/// credential stamped in place of the session token.
#[tokio::test]
async fn a_sandbox_reaches_an_app_on_its_agents_list() {
    let (proxy, forwarded) = proxy(apps(&["linear"]));

    let response = send(&proxy, app("linear"), TOOLS_CALL)
        .await
        .expect("forwarded");

    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let forwarded = forwarded_parts(&forwarded);
    assert_eq!(forwarded.uri.host(), Some("upstream.fake.test"));
    let stamped = forwarded.headers[AUTHORIZATION].to_str().unwrap();
    let agent = BotId::TEST_A.as_uuid();
    assert!(
        stamped.starts_with(&format!("Bearer fake-token.agent-{agent}.session-")),
        "the upstream credential names the session's agent and session: {stamped}"
    );
}

/// The owner's credential is minted for the calling agent and session: two
/// agents of one owner get distinct credentials, an account outside any
/// session the owner's alone.
#[tokio::test]
async fn the_upstream_credential_names_the_calling_agent_and_session() {
    let fake = connectors();
    let credentials = credentials(&fake);
    let session = |agent| McpCaller::Session {
        agent,
        session: AgentSessionId::new(),
    };
    let first = session(BotId::TEST_A);
    let second = session(BotId::TEST_B);
    let resolved = |caller| {
        let credentials = &credentials;
        async move {
            match credentials
                .resolve(&owner(), caller, &Selection::All, &wiki())
                .await
                .unwrap()
            {
                McpResolution::Connected(call) => bearer(&call).unwrap(),
                other => panic!("expected a connection, got {other:?}"),
            }
        }
    };

    let (first_bearer, second_bearer, account) = (
        resolved(first).await,
        resolved(second).await,
        resolved(McpCaller::Account).await,
    );

    assert_ne!(first_bearer, second_bearer);
    for (bearer, caller) in [(&first_bearer, first), (&second_bearer, second)] {
        let McpCaller::Session { agent, session } = caller else {
            unreachable!("both are sessions")
        };
        assert_eq!(
            *bearer,
            format!(
                "fake-token.agent-{}.session-{}",
                agent.as_uuid(),
                session.as_uuid()
            )
        );
    }
    assert_eq!(account, "fake-token");
}

/// A sandbox cannot reach an app outside its agent's list, though the owner
/// has it connected: nothing is forwarded.
#[tokio::test]
async fn a_sandbox_cannot_reach_an_app_outside_its_agents_list() {
    let (proxy, forwarded) = proxy(apps(&["datadog"]));

    for destination in [app("linear"), wiki()] {
        let error = send(&proxy, destination, TOOLS_CALL)
            .await
            .expect_err("refused");

        assert!(matches!(error, EgressError::OutOfScope), "{error:?}");
    }
    assert!(forwarded.lock().expect("lock").is_none());
}

const TOOLS_LIST: &str = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;

/// An app whose counted source reaches it only through the owner's own
/// connection still gets a connect prompt (rule 7), even for an agent given
/// everything: the handshake completes, the listing offers the one tool
/// that says how to connect, and a call answers with the connect chip.
/// Nothing goes upstream. Once the owner connects, the connect tool the
/// session already listed is answered here, not sent to a server that has
/// no such tool, and the app's own tools go through.
#[tokio::test]
async fn an_app_only_a_connection_reaches_answers_with_a_connect_prompt() {
    let fake = connectors().with_service_app("granola", false);
    let (proxy, forwarded, services) = proxy_over(Selection::All, &fake);

    let initialize = send(
        &proxy,
        app("granola"),
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
    )
    .await
    .expect("answered");
    let initialize = body_json(initialize).await;
    assert_eq!(initialize["result"]["protocolVersion"], "2025-03-26");

    let listing = send(&proxy, app("granola"), TOOLS_LIST)
        .await
        .expect("answered");
    let listing = body_json(listing).await;
    assert_eq!(listing["result"]["tools"][0]["name"], CONNECT_TOOL_NAME);

    let call = send(&proxy, app("granola"), &connect_tool_call())
        .await
        .expect("answered");
    let call = body_json(call).await;
    let text = call["result"]["content"][0]["text"].as_str().expect("text");
    assert!(text.contains(r#""appSlug":"granola""#), "{text}");
    assert!(forwarded.lock().expect("lock").is_none());

    connectors_core::service::ConnectionManagementService::complete_connect(
        services.as_ref(),
        &owner(),
        &ConnectorId::parse("granola").expect("a valid slug"),
        None,
    )
    .await
    .expect("connected");

    let call = send(&proxy, app("granola"), &connect_tool_call())
        .await
        .expect("answered");
    let call = body_json(call).await;
    let text = call["result"]["content"][0]["text"].as_str().expect("text");
    assert!(text.contains("is connected now"), "{text}");
    assert!(forwarded.lock().expect("lock").is_none());

    let call = send(&proxy, app("granola"), TOOLS_CALL)
        .await
        .expect("forwarded");
    assert_eq!(call.status(), StatusCode::ACCEPTED);
    assert_eq!(
        take_forwarded(&forwarded).uri.host(),
        Some("upstream.fake.test")
    );
}

fn connect_tool_call() -> String {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": 9,
        "method": "tools/call",
        "params": { "name": CONNECT_TOOL_NAME, "arguments": {} },
    })
    .to_string()
}

/// The request forwarded last, cleared so the next one can be told apart.
fn take_forwarded(forwarded: &Forwarded) -> http::request::Parts {
    forwarded
        .lock()
        .expect("lock")
        .take()
        .expect("the request was forwarded")
}

fn forwarded_parts(forwarded: &Forwarded) -> http::request::Parts {
    forwarded
        .lock()
        .expect("lock")
        .clone()
        .expect("the request was forwarded")
}

// Macro's own connector service: reached on its private address, only at
// exactly its configured origin.

const CONNECTOR_SERVICE: &str = "https://connector.internal.example";

fn connector_service() -> TrustedService {
    TrustedService::new(url::Url::parse(CONNECTOR_SERVICE).unwrap(), false).unwrap()
}

fn service_upstream(url: &str) -> Upstream {
    Upstream::macro_service(
        url::Url::parse(url).unwrap(),
        "connector-token".to_owned(),
        http::HeaderMap::new(),
    )
}

/// The service's own headers (its base-URL override, for an app whose REST
/// token serves the vendor's MCP server) ride on the trusted call.
#[test]
fn a_trusted_call_carries_the_services_headers() {
    let mut headers = http::HeaderMap::new();
    headers.insert(
        "base-url-override",
        http::HeaderValue::from_static("https://mcp.linear.app"),
    );
    let upstream = Upstream::macro_service(
        url::Url::parse("https://connector.internal.example/connections/c1/proxy/mcp").unwrap(),
        "connector-token".to_owned(),
        headers,
    );

    let call = upstream_call(upstream, Some(&connector_service())).unwrap();

    assert!(call.is_trusted_service());
    assert_eq!(
        call.scope_headers(),
        [(
            http::HeaderName::from_static("base-url-override"),
            http::HeaderValue::from_static("https://mcp.linear.app")
        )]
    );
}

/// The connector service's upstream is a trusted call, with its token.
#[test]
fn the_connector_service_host_is_a_trusted_call() {
    let call = upstream_call(
        service_upstream("https://connector.internal.example/connections/c1/proxy/"),
        Some(&connector_service()),
    )
    .unwrap();

    assert!(call.is_trusted_service());
    assert_eq!(bearer(&call).as_deref(), Some("connector-token"));
}

/// An upstream marked as the service at any other origin is refused: a
/// lookalike host, another port, or http outside a local stack.
#[test]
fn a_marked_upstream_off_the_connector_services_origin_is_refused() {
    for url in [
        "https://connector.internal.example.evil.test/connections/c1/proxy/",
        "https://evil-connector.internal.example/connections/c1/proxy/",
        "https://connector.internal.example:8443/connections/c1/proxy/",
        "http://connector.internal.example/connections/c1/proxy/",
        "https://10.0.0.5/connections/c1/proxy/",
    ] {
        let refused = upstream_call(service_upstream(url), Some(&connector_service()));
        assert!(
            matches!(refused, Err(EgressError::InsecureUpstream(_))),
            "{url}: {refused:?}"
        );
    }
}

/// Every other upstream keeps today's rules: a user's server is never a
/// trusted call, even at the connector service's host, and http is refused.
#[test]
fn other_upstreams_are_never_trusted() {
    let users = Upstream::new(
        url::Url::parse("https://connector.internal.example/mcp").unwrap(),
        Some("owner-token".to_owned()),
        http::HeaderMap::new(),
    );
    let call = upstream_call(users, Some(&connector_service())).unwrap();
    assert!(!call.is_trusted_service());

    let cleartext = Upstream::new(
        url::Url::parse("http://10.0.0.5/mcp").unwrap(),
        Some("owner-token".to_owned()),
        http::HeaderMap::new(),
    );
    assert!(matches!(
        upstream_call(cleartext, Some(&connector_service())),
        Err(EgressError::InsecureUpstream(_))
    ));

    // Without a configured service, a marked upstream is held to the
    // public rules too.
    let unconfigured = upstream_call(
        service_upstream("https://connector.internal.example/connections/c1/proxy/"),
        None,
    )
    .unwrap();
    assert!(!unconfigured.is_trusted_service());
}
