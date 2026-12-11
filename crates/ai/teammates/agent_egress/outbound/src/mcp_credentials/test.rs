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
use {integration_catalog::fake::FakeConnection, integration_catalog::fake::FakeConnectors};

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
) -> ConnectorsMcpCredentials<integrations_core::mcp_runtime::Connectors> {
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
    // The call carries who serves it, for the proxy's audit.
    let by = call.server().expect("served by the connection");
    assert_eq!(by.app.as_str(), "linear");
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

/// A listed app the owner cannot use yet is not refused: never connected,
/// turned off and needing authorization again all resolve as not
/// connected, so the proxy answers with the connect prompt. No source
/// addresses an app for an owner who has not connected it.
#[tokio::test]
async fn a_listed_app_the_owner_cannot_use_resolves_as_not_connected() {
    for fake in [
        connectors(),
        connectors().with_connection(&owner(), FakeConnection::app("datadog").disabled()),
        connectors().with_connection(&owner(), FakeConnection::app("datadog").needs_reauth()),
    ] {
        let resolution = resolve(&fake, &apps(&["datadog"]), &app("datadog"))
            .await
            .expect("resolved");

        assert!(
            matches!(resolution, McpResolution::NotConnected),
            "{resolution:?}"
        );
    }
}

/// A listed app whose counted source reaches it only through the owner's
/// own connection (an overlaid app's server, the GitHub link) resolves as
/// not connected: the proxy answers with the connect prompt.
#[tokio::test]
async fn a_listed_app_only_a_connection_reaches_resolves_as_not_connected() {
    let fake = connectors().with_overlay("stripe", "https://mcp.stripe.com");
    for slug in ["stripe", "github"] {
        let resolution = resolve(&fake, &apps(&[slug]), &app(slug))
            .await
            .expect("resolved");

        assert!(
            matches!(resolution, McpResolution::NotConnected),
            "{slug}: {resolution:?}"
        );
    }
}

/// A listed app nothing in the catalog serves cannot be connected, so it
/// resolves as unavailable: a connect button for it would fail.
#[tokio::test]
async fn a_listed_app_nothing_serves_resolves_as_unavailable() {
    let resolution = resolve(&connectors(), &apps(&["pagerduty"]), &app("pagerduty"))
        .await
        .expect("resolved");

    assert!(
        matches!(resolution, McpResolution::Unavailable),
        "{resolution:?}"
    );
}

/// An unconnected app outside the agent's list is refused, never addressed.
#[tokio::test]
async fn an_unconnected_app_outside_the_agents_list_is_refused() {
    let error = resolve(&connectors(), &apps(&["linear"]), &app("datadog"))
        .await
        .expect_err("refused");

    assert!(matches!(error, EgressError::OutOfScope), "{error:?}");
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
    ConnectorsMcpCredentials<integrations_core::mcp_runtime::Connectors>,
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
    Arc<integrations_core::mcp_runtime::Connectors>,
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
    assert_eq!(forwarded.headers[AUTHORIZATION], "Bearer fake-token");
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
    let fake = connectors();
    let (proxy, forwarded, services) = proxy_over(Selection::All, &fake);

    let initialize = send(
        &proxy,
        app("github"),
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
    )
    .await
    .expect("answered");
    let initialize = body_json(initialize).await;
    assert_eq!(initialize["result"]["protocolVersion"], "2025-03-26");

    let listing = send(&proxy, app("github"), TOOLS_LIST)
        .await
        .expect("answered");
    let listing = body_json(listing).await;
    assert_eq!(listing["result"]["tools"][0]["name"], CONNECT_TOOL_NAME);

    let call = send(&proxy, app("github"), &connect_tool_call())
        .await
        .expect("answered");
    let call = body_json(call).await;
    let text = call["result"]["content"][0]["text"].as_str().expect("text");
    assert!(text.contains(r#""appSlug":"github""#), "{text}");
    assert!(forwarded.lock().expect("lock").is_none());

    integrations_core::service::ConnectionManagementService::complete_connect(
        services.as_ref(),
        &owner(),
        &ConnectorId::parse("github").expect("a valid slug"),
    )
    .await
    .expect("connected");

    let call = send(&proxy, app("github"), &connect_tool_call())
        .await
        .expect("answered");
    let call = body_json(call).await;
    let text = call["result"]["content"][0]["text"].as_str().expect("text");
    assert!(text.contains("is connected now"), "{text}");
    assert!(forwarded.lock().expect("lock").is_none());

    let call = send(&proxy, app("github"), TOOLS_CALL)
        .await
        .expect("forwarded");
    assert_eq!(call.status(), StatusCode::ACCEPTED);
    assert_eq!(
        take_forwarded(&forwarded).uri.host(),
        Some("upstream.fake.test")
    );
}

/// A call on an app nothing serves says it is not available, with no
/// connect button, and nothing goes upstream.
#[tokio::test]
async fn an_app_nothing_serves_answers_that_it_is_not_available() {
    let (proxy, forwarded) = proxy(apps(&["pagerduty"]));

    let call = send(&proxy, app("pagerduty"), TOOLS_CALL)
        .await
        .expect("answered");
    let call = body_json(call).await;
    let text = call["result"]["content"][0]["text"].as_str().expect("text");
    assert!(text.contains("not available in Macro right now"), "{text}");
    assert!(!text.contains("m-connect-app"), "{text}");
    assert!(forwarded.lock().expect("lock").is_none());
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

/// An upstream that fails every request carrying `broken` (a 503, as a
/// cached session gone bad), answers the rest `202`, and keeps every
/// bearer it was sent.
struct FailingSession {
    broken: &'static str,
    bearers: Arc<Mutex<Vec<String>>>,
}

impl Forwarder for FailingSession {
    async fn forward(&self, request: ProxyRequest) -> Result<ProxyResponse, EgressError> {
        let bearer = request
            .headers()
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .trim_start_matches("Bearer ")
            .to_owned();
        self.bearers.lock().expect("lock").push(bearer.clone());
        let mut response = http::Response::new(empty());
        *response.status_mut() = if bearer == self.broken {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::ACCEPTED
        };
        Ok(response)
    }
}

/// A cached session (Nango's) that fails a sandbox's request is dropped by
/// its source: the next request through the proxy goes out on a fresh
/// session and works, with no reconnect. A connection whose upstream is
/// not cached is reached with the same credential after a failure.
#[tokio::test]
async fn a_failed_request_on_a_cached_session_moves_the_next_to_a_fresh_one() {
    let fake = FakeConnectors::new()
        .with_connection(
            &owner(),
            FakeConnection::app("hubspot")
                .named("HubSpot")
                .cached_sessions(),
        )
        .with_connection(&owner(), FakeConnection::app("linear").named("Linear"));
    let bearers = Arc::new(Mutex::new(Vec::new()));
    let proxy = EgressServiceImpl::new(
        Granting(Selection::All),
        ConnectorsMcpCredentials::new(Arc::new(fake.build())),
        NoGit,
        FailingSession {
            broken: "fake-session-1",
            bearers: Arc::clone(&bearers),
        },
    );
    let token = SessionToken::new("session-token");
    let send = |destination: McpDestination| {
        proxy.proxy(
            &token,
            EgressTarget::McpServer(destination),
            json(TOOLS_CALL),
        )
    };

    let failed = send(app("hubspot")).await.expect("forwarded");
    let next = send(app("hubspot")).await.expect("forwarded");
    let again = send(app("hubspot")).await.expect("forwarded");
    send(app("linear")).await.expect("forwarded");
    send(app("linear")).await.expect("forwarded");

    assert_eq!(failed.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(next.status(), StatusCode::ACCEPTED);
    assert_eq!(again.status(), StatusCode::ACCEPTED);
    assert_eq!(
        *bearers.lock().expect("lock"),
        [
            "fake-session-1",
            "fake-session-2",
            "fake-session-2",
            "fake-token",
            "fake-token"
        ],
    );
}
