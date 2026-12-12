//! With `enable-agent-permissions` off, DSS behind `split_by_flag` answers
//! every request exactly as DSS without the agent-permissions routes does:
//! every route in its OpenAPI document and every route `api_router` mounts
//! outside it (webhooks, the internal call router, internal routes,
//! GraphQL, websockets), each method, wrong methods, every mount, unknown
//! paths, CORS preflights to other paths, the docs and a websocket upgrade.
//! A CORS preflight to an agent-permissions route gets DSS's CORS answer
//! whatever the flag: it carries no caller, and without that answer a
//! browser never sends the request. The layering
//! is production's (`with_service_layers`, `mount_routes`, `split_app`,
//! `with_docs`); only the handlers are stand-ins, one per route. The plain app is what DSS served before the split:
//! its layered routes with the docs merged on top.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use agent_correlation_core::{Correlation, CorrelationError, CorrelationRepository};
use agent_permissions_inbound::axum_router::AgentPermissionsRouterState;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::routing::{MethodFilter, MethodRouter, get};
use futures::{SinkExt as _, StreamExt as _};
use http_body_util::BodyExt as _;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_authorization_core::models::{
    InternalIdentityClaims, MacroAuthorizationError, ValidatedCredential,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rootcause::Report;
use sqlx::types::Uuid;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tower::ServiceExt as _;

use super::*;
use crate::api::context::DssAgentPermissionsService;

const PERSON: &str = "person";
const ORIGIN: &str = "http://localhost:5173";
/// Headers that differ on every response whatever serves it.
const PER_RESPONSE: [&str; 2] = ["x-request-id", "date"];
/// Set in process only by axum's handler routes (the split's outer
/// fallback): hyper writes it from the body on the wire either way, and the
/// bodies are compared byte for byte.
const FROM_THE_BODY: &str = "content-length";

/// `person` is a signed-in person; anything else is refused.
#[derive(Clone)]
struct FakeAuthorization;

fn context() -> UserContext {
    UserContext {
        user_id: "macro|split@example.com".to_owned(),
        fusion_user_id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_owned(),
        permissions: None,
        organization_id: None,
    }
}

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        match jwt {
            PERSON => Ok(context()),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        match jwt {
            PERSON => Ok(ValidatedCredential::session(context())),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

/// The flag, `on` or off for everyone, counting reads.
#[derive(Default)]
struct Rollout {
    on: bool,
    reads: AtomicUsize,
}

impl agent_permissions_core::ports::PermissionsRollout for Rollout {
    async fn enabled(&self, _: &MacroUserIdStr<'static>) -> bool {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.on
    }
}

/// No request here carries a correlation.
struct NoCorrelations;

#[async_trait::async_trait]
impl CorrelationRepository for NoCorrelations {
    async fn create(
        &self,
        _: Uuid,
        _: Uuid,
        _: Option<agent_correlation_core::SessionScope>,
    ) -> Result<Uuid, CorrelationError> {
        Err(CorrelationError::NotFound)
    }

    async fn find(&self, _: Uuid) -> Result<Option<Correlation>, CorrelationError> {
        Ok(None)
    }
}

fn correlation() -> agent_correlation_inbound::CorrelationState {
    agent_correlation_inbound::CorrelationState::new(
        NoCorrelations,
        JwtValidationArgs::new_testing(),
    )
}

/// `{name}` segments renamed by position, so two documented routes that
/// name the same segment differently don't collide.
fn positional(path: &str) -> String {
    let mut n = 0;
    path.split('/')
        .map(|segment| {
            if segment.starts_with('{') && segment.ends_with('}') {
                n += 1;
                format!("{{p{n}}}")
            } else {
                segment.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// `path` with each `{..}` segment filled in.
fn concrete(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if segment.starts_with('{') && segment.ends_with('}') {
                "00000000-0000-0000-0000-000000000001".to_owned()
            } else {
                segment.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Every documented path and its methods.
fn documented() -> BTreeMap<String, Vec<Method>> {
    let doc = swagger::ApiDoc::openapi();
    doc.paths
        .paths
        .iter()
        .map(|(path, item)| {
            let methods = [
                (Method::GET, item.get.is_some()),
                (Method::PUT, item.put.is_some()),
                (Method::POST, item.post.is_some()),
                (Method::DELETE, item.delete.is_some()),
                (Method::OPTIONS, item.options.is_some()),
                (Method::HEAD, item.head.is_some()),
                (Method::PATCH, item.patch.is_some()),
                (Method::TRACE, item.trace.is_some()),
            ]
            .into_iter()
            .filter_map(|(method, present)| present.then_some(method))
            .collect::<Vec<_>>();
            (positional(path), methods)
        })
        .fold(BTreeMap::new(), |mut all, (path, methods)| {
            all.entry(path).or_insert_with(Vec::new).extend(methods);
            all
        })
}

fn is_agent_permissions(path: &str) -> bool {
    path.starts_with("/agent-permissions")
}

/// Routes `api_router` mounts under every version that its OpenAPI
/// document leaves out (GraphQL, websockets, internal routes, routers whose
/// handlers carry no `utoipa::path`). One already documented is skipped.
const UNDOCUMENTED: &[(&str, &[Method])] = &[
    ("/sync/ws", &[Method::GET]),
    ("/items/soup/graphql", &[Method::GET, Method::POST]),
    ("/items/soup/graphql/ws", &[Method::GET]),
    ("/items/soup/graphql/stream", &[Method::POST]),
    ("/documents/{p}/text", &[Method::GET]),
    ("/documents/{p}/{p}/key", &[Method::GET]),
    ("/documents/{p}/duplicates", &[Method::GET]),
    ("/documents/{p}/duplicates/dismiss", &[Method::POST]),
    ("/documents/{p}/duplicates/{p}/delete_this", &[Method::POST]),
    ("/documents/{p}/cached_snapshot_url", &[Method::GET]),
    ("/documents/{p}/snapshot", &[Method::PUT]),
    ("/projects/mark_uploaded", &[Method::POST]),
    ("/github/sync-redirect", &[Method::GET]),
    ("/properties/task_settings", &[Method::GET, Method::PATCH]),
    ("/properties/status_options", &[Method::POST]),
    ("/properties/status_options/order", &[Method::PUT]),
    ("/properties/status_options/{p}", &[Method::PATCH]),
    ("/properties/status_options/{p}/archive", &[Method::POST]),
    ("/properties/tags", &[Method::GET, Method::POST]),
    ("/properties/definitions/{p}/options", &[Method::GET]),
    ("/channels/{p}/bots/{p}", &[Method::DELETE]),
    ("/internal/users/populate_items", &[Method::POST]),
    ("/internal/documents", &[Method::POST]),
    ("/internal/documents/{p}", &[Method::PUT]),
    ("/internal/documents/{p}/basic", &[Method::GET]),
    ("/internal/documents/{p}/content-uploaded", &[Method::POST]),
    ("/internal/documents/{p}/upload-ready", &[Method::POST]),
    ("/internal/documents/{p}/text", &[Method::GET]),
    ("/internal/documents/{p}/snapshot", &[Method::PUT]),
    ("/internal/documents/{p}/{p}/key", &[Method::GET]),
    ("/internal/documents/metadata", &[Method::POST]),
    ("/internal/documents/list_with_access", &[Method::GET]),
    ("/internal/threads/{p}/access_level", &[Method::GET]),
    ("/internal/item_ids", &[Method::GET]),
    ("/internal/validate_item_ids", &[Method::POST]),
    ("/internal/notifications/project/{p}", &[Method::GET]),
    ("/internal/github/index-pull-requests", &[Method::POST]),
];

/// The routes `api_router` mounts only unversioned, at the root and under
/// `/dss`: the webhook router (guest call chat, call webhooks and guest
/// joins, cal.com) and the internal call router. `/health` is the real
/// health router's.
const UNVERSIONED: &[(&str, &[Method])] = &[
    ("/call/guest-chat/{p}", &[Method::GET, Method::POST]),
    ("/call/guest-chat/{p}/thread", &[Method::GET]),
    ("/call/guest-chat/{p}/messages", &[Method::POST]),
    (
        "/call/guest-chat/{p}/messages/{p}",
        &[Method::PATCH, Method::DELETE],
    ),
    (
        "/call/guest-chat/{p}/messages/{p}/reactions",
        &[Method::POST],
    ),
    ("/call/join/{p}", &[Method::GET, Method::POST]),
    ("/call/join/{p}/participants", &[Method::GET]),
    ("/call/join/{p}/leave", &[Method::POST]),
    ("/call/webhook", &[Method::POST]),
    ("/call/ring-status/{p}", &[Method::GET]),
    ("/call/ring-status/{p}/decline", &[Method::POST]),
    ("/call/{p}/transcript", &[Method::POST]),
    ("/cal/webhook", &[Method::POST]),
];

/// `routes` as path to methods, paths positional.
fn listed(routes: &[(&str, &[Method])]) -> BTreeMap<String, Vec<Method>> {
    routes
        .iter()
        .map(|(path, methods)| (positional(path), methods.to_vec()))
        .collect()
}

/// What DSS without agent permissions serves under every version: the
/// documented routes except the agent-permissions ones, `/health` and the
/// unversioned ones, plus the undocumented routes.
fn versioned_routes() -> BTreeMap<String, Vec<Method>> {
    let unversioned = listed(UNVERSIONED);
    let mut routes: BTreeMap<String, Vec<Method>> = documented()
        .into_iter()
        .filter(|(path, _)| {
            !is_agent_permissions(path) && path != "/health" && !unversioned.contains_key(path)
        })
        .collect();
    for (path, methods) in listed(UNDOCUMENTED) {
        routes.entry(path).or_insert(methods);
    }
    routes
}

/// Every path any call tries, with its methods.
fn every_route() -> BTreeMap<String, Vec<Method>> {
    let mut routes = documented();
    for (path, methods) in listed(UNDOCUMENTED).into_iter().chain(listed(UNVERSIONED)) {
        routes.entry(path).or_insert(methods);
    }
    routes
}

/// A stand-in for each of `routes`, answering which route it is; the sync
/// websocket echoes.
fn stand_ins_for(routes: BTreeMap<String, Vec<Method>>) -> Router {
    let mut router = Router::new();
    for (path, methods) in routes {
        if path == "/sync/ws" {
            continue;
        }
        let mut route = MethodRouter::new();
        for method in methods {
            let answer = format!("{method} {path}");
            let filter = MethodFilter::try_from(method).unwrap();
            route = route.on(filter, move || async move {
                ([("x-stand-in", "1")], answer.clone())
            });
        }
        router = router.route(&path, route);
    }
    router
}

/// A stand-in for each route DSS serves under every version except the
/// agent-permissions ones (DSS without them), plus the sync websocket.
fn stand_ins() -> Router {
    stand_ins_for(versioned_routes()).route(
        "/sync/ws",
        get(|upgrade: WebSocketUpgrade| async move {
            upgrade.on_upgrade(|mut socket| async move {
                while let Some(Ok(message)) = socket.recv().await {
                    if let Message::Text(text) = message
                        && socket.send(Message::Text(text)).await.is_err()
                    {
                        return;
                    }
                }
            })
        }),
    )
}

fn layered(versioned: Router) -> Router {
    let unversioned = stand_ins_for(listed(UNVERSIONED)).merge(health::router());
    with_service_layers(mount_routes(versioned, unversioned), correlation())
}

/// DSS behind `split_by_flag`.
fn split(rollout: &Arc<Rollout>) -> Router {
    let state = AgentPermissionsRouterState::<DssAgentPermissionsService, _, _>::new(
        None,
        MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
        Arc::clone(rollout),
    );
    let with = stand_ins().merge(agent_permissions_inbound::axum_router::router(
        state.clone(),
    ));
    split_app(state, layered(with), layered(stand_ins()))
}

/// DSS without agent permissions, as it was served before them.
fn plain() -> Router {
    with_docs(layered(stand_ins()), swagger::ApiDoc::openapi())
}

#[derive(Debug, PartialEq)]
struct Answer {
    status: StatusCode,
    headers: BTreeMap<String, Vec<String>>,
    body: Vec<u8>,
}

fn comparable(headers: &HeaderMap) -> BTreeMap<String, Vec<String>> {
    let mut all = BTreeMap::<String, Vec<String>>::new();
    for (name, value) in headers {
        let name = name.as_str().to_owned();
        if name == FROM_THE_BODY {
            continue;
        }
        let value = if PER_RESPONSE.contains(&name.as_str()) {
            "(per response)".to_owned()
        } else {
            String::from_utf8_lossy(value.as_bytes()).into_owned()
        };
        all.entry(name).or_default().push(value);
    }
    all
}

#[derive(Clone, Debug)]
struct Call {
    method: Method,
    uri: String,
    headers: Vec<(header::HeaderName, &'static str)>,
}

async fn answer(app: Router, call: &Call) -> Answer {
    let mut request = axum::http::Request::builder()
        .method(call.method.clone())
        .uri(&call.uri);
    for (name, value) in &call.headers {
        request = request.header(name, *value);
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    Answer {
        status: response.status(),
        headers: comparable(response.headers()),
        body: response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    }
}

fn calls() -> Vec<Call> {
    let signed_in: Vec<(header::HeaderName, &'static str)> =
        vec![(header::AUTHORIZATION, "Bearer person")];
    let browser: Vec<(header::HeaderName, &'static str)> = vec![
        (header::AUTHORIZATION, "Bearer person"),
        (header::ORIGIN, ORIGIN),
        (header::ACCEPT_ENCODING, "gzip"),
    ];
    let preflight: Vec<(header::HeaderName, &'static str)> = vec![
        (header::ORIGIN, ORIGIN),
        (header::ACCESS_CONTROL_REQUEST_METHOD, "PUT"),
        (
            header::ACCESS_CONTROL_REQUEST_HEADERS,
            "authorization,content-type",
        ),
    ];
    let mut calls = Vec::new();
    let mut paths = Vec::new();
    for (path, methods) in every_route() {
        let path = concrete(&path);
        for prefix in ["", "/v2", "/v9", "/dss", "/dss/v2"] {
            let uri = format!("{prefix}{path}");
            let wrong = if methods.contains(&Method::PATCH) {
                Method::TRACE
            } else {
                Method::PATCH
            };
            for method in methods.iter().cloned().chain([wrong]) {
                for headers in [Vec::new(), signed_in.clone(), browser.clone()] {
                    calls.push(Call {
                        method: method.clone(),
                        uri: uri.clone(),
                        headers,
                    });
                }
            }
            paths.push(uri);
        }
    }
    for uri in [
        "/no/such/path",
        "/v2/no/such/path",
        "/agent-permissions/no/such/path",
        "/v2/agent-permissions/catalog/extra",
    ] {
        paths.push(uri.to_owned());
        for headers in [Vec::new(), signed_in.clone(), browser.clone()] {
            calls.push(Call {
                method: Method::GET,
                uri: uri.to_owned(),
                headers,
            });
        }
    }
    for uri in paths {
        calls.push(Call {
            method: Method::OPTIONS,
            uri,
            headers: preflight.clone(),
        });
    }
    for uri in [
        "/docs/",
        "/api-doc/openapi.json",
        "/dss/docs/",
        "/dss/api-doc/openapi.json",
        "/healthy",
        "/health",
    ] {
        calls.push(Call {
            method: Method::GET,
            uri: uri.to_owned(),
            headers: browser.clone(),
        });
    }
    calls
}

/// Run `test` on a runtime whose threads have 16 MiB of stack: unoptimized,
/// building DSS's OpenAPI document and its layered router takes more than a
/// test thread's 2 MiB (as `swagger::test` notes).
fn on_a_big_stack<F>(test: fn() -> F)
where
    F: std::future::Future<Output = ()> + 'static,
{
    const STACK: usize = 16 * 1024 * 1024;
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_stack_size(STACK)
                .enable_all()
                .build()
                .unwrap()
                .block_on(test())
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn flag_off_every_request_is_answered_as_without_agent_permissions() {
    on_a_big_stack(every_request_is_answered_as_without);
}

#[test]
fn flag_on_the_routes_answer_under_every_mount() {
    on_a_big_stack(the_routes_answer_under_every_mount);
}

#[test]
fn flag_off_a_websocket_upgrade_is_served_as_before() {
    on_a_big_stack(a_websocket_upgrade_is_served_as_before);
}

async fn every_request_is_answered_as_without() {
    let documented = documented();
    assert!(
        documented.len() > 100,
        "the OpenAPI document lists DSS's routes"
    );
    assert!(
        documented.keys().any(|path| is_agent_permissions(path)),
        "and the agent-permissions routes"
    );
    let rollout = Arc::new(Rollout::default());
    let (split, plain) = (split(&rollout), plain());
    let calls = calls();
    let mut stand_ins_reached = 0;
    let mut routes_reached = std::collections::BTreeSet::new();
    let mut reads = 0;
    for call in &calls {
        if is_preflight(call) && call.uri.contains("agent-permissions") {
            continue;
        }
        let before = answer(plain.clone(), call).await;
        let now = answer(split.clone(), call).await;
        assert_eq!(
            now, before,
            "{} {} {:?}",
            call.method, call.uri, call.headers
        );
        if before.headers.contains_key("x-stand-in") {
            stand_ins_reached += 1;
            routes_reached.insert(String::from_utf8_lossy(&before.body).into_owned());
        }
        let signed_in = call
            .headers
            .iter()
            .any(|(name, _)| name == header::AUTHORIZATION);
        if signed_in && call.uri.contains("agent-permissions") {
            reads += 1;
        }
    }
    assert!(
        stand_ins_reached > calls.len() / 4,
        "the calls reach the routes ({stand_ins_reached} of {})",
        calls.len()
    );
    // Each route mounted outside the OpenAPI document was reached, so the
    // calls cover it rather than a 404 both ways.
    for (path, methods) in listed(UNDOCUMENTED).into_iter().chain(listed(UNVERSIONED)) {
        if path == "/sync/ws" || documented.contains_key(&path) {
            continue;
        }
        for method in methods {
            let route = format!("{method} {path}");
            assert!(routes_reached.contains(&route), "{route} was never reached");
        }
    }
    assert_eq!(
        rollout.reads.load(Ordering::SeqCst),
        reads,
        "only signed-in requests to agent-permissions paths read the flag"
    );
}

fn is_preflight(call: &Call) -> bool {
    call.method == Method::OPTIONS
        && call
            .headers
            .iter()
            .any(|(name, _)| name == header::ACCESS_CONTROL_REQUEST_METHOD)
}

#[test]
fn a_preflight_to_the_routes_gets_the_cors_answer_whatever_the_flag() {
    on_a_big_stack(a_preflight_gets_the_cors_answer);
}

/// The web app calls these routes cross-origin with a bearer token, so the
/// browser first sends a preflight, which carries no credentials. It gets
/// DSS's CORS answer, flag on or off, at every mount, without reading the
/// flag; a 404 without CORS headers there made every call fail in the
/// browser.
async fn a_preflight_gets_the_cors_answer() {
    for on in [false, true] {
        let rollout = Arc::new(Rollout {
            on,
            ..Rollout::default()
        });
        let split = split(&rollout);
        for prefix in ["", "/v2", "/dss", "/dss/v2"] {
            for (path, method) in [
                ("/agent-permissions/catalog", "GET"),
                (
                    "/agent-permissions/agents/00000000-0000-0000-0000-000000000001",
                    "GET",
                ),
                (
                    "/agent-permissions/agents/00000000-0000-0000-0000-000000000001/policy",
                    "PUT",
                ),
                (
                    "/agent-permissions/policies/00000000-0000-0000-0000-000000000001/entries",
                    "PUT",
                ),
            ] {
                let uri = format!("{prefix}{path}");
                let call = Call {
                    method: Method::OPTIONS,
                    uri: uri.clone(),
                    headers: vec![
                        (header::ORIGIN, ORIGIN),
                        (header::ACCESS_CONTROL_REQUEST_METHOD, method),
                        (
                            header::ACCESS_CONTROL_REQUEST_HEADERS,
                            "authorization,content-type",
                        ),
                    ],
                };
                let answered = answer(split.clone(), &call).await;
                assert_eq!(answered.status, StatusCode::OK, "{uri} (flag {on})");
                assert_eq!(
                    answered.headers.get("access-control-allow-origin"),
                    Some(&vec![ORIGIN.to_owned()]),
                    "{uri} (flag {on})"
                );
            }
        }
        assert_eq!(
            rollout.reads.load(Ordering::SeqCst),
            0,
            "a preflight reads no flag"
        );
    }
}

#[test]
fn browsers_can_read_retry_after_at_every_mount() {
    on_a_big_stack(retry_after_is_exposed);
}

/// The web app backs off by a 503's `Retry-After` (cache stream refusals,
/// dictation capacity). It is not CORS-safelisted, so DSS's CORS layer must
/// expose it; a service-level `expose_headers` would replace the shared
/// layer's list.
async fn retry_after_is_exposed() {
    let rollout = Arc::new(Rollout {
        on: true,
        ..Rollout::default()
    });
    let split = split(&rollout);
    for prefix in ["", "/v2", "/dss", "/dss/v2"] {
        let uri = format!("{prefix}/agent-permissions/catalog");
        let call = Call {
            method: Method::GET,
            uri: uri.clone(),
            headers: vec![
                (header::ORIGIN, ORIGIN),
                (header::AUTHORIZATION, "Bearer person"),
            ],
        };
        let answered = answer(split.clone(), &call).await;
        let exposed = answered
            .headers
            .get("access-control-expose-headers")
            .map(|values| values.join(",").to_ascii_lowercase())
            .unwrap_or_default();
        assert!(
            exposed.split(',').any(|name| name.trim() == "retry-after"),
            "{uri}: {exposed:?}"
        );
    }
}

/// Flag on, a signed-in caller reaches the agent-permissions routes at every
/// mount (no service here, so they answer 503); signed out, still 404.
async fn the_routes_answer_under_every_mount() {
    let rollout = Arc::new(Rollout {
        on: true,
        ..Rollout::default()
    });
    let split = split(&rollout);
    for prefix in ["", "/v2", "/dss", "/dss/v2"] {
        let uri = format!("{prefix}/agent-permissions/catalog");
        let signed_in = Call {
            method: Method::GET,
            uri: uri.clone(),
            headers: vec![(header::AUTHORIZATION, "Bearer person")],
        };
        let reached = answer(split.clone(), &signed_in).await;
        assert_eq!(reached.status, StatusCode::SERVICE_UNAVAILABLE, "{uri}");
        let signed_out = Call {
            headers: Vec::new(),
            ..signed_in
        };
        let closed = answer(split.clone(), &signed_out).await;
        assert_eq!(closed.status, StatusCode::NOT_FOUND, "{uri}");
    }
}

/// A websocket upgrade, over a real connection, works the same through the
/// split.
async fn a_websocket_upgrade_is_served_as_before() {
    let rollout = Arc::new(Rollout::default());
    for app in [split(&rollout), plain()] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app.into_make_service())
                .await
                .unwrap();
        });
        for path in ["/sync/ws", "/v2/sync/ws", "/dss/sync/ws"] {
            let (mut socket, response) =
                tokio_tungstenite::connect_async(format!("ws://{address}{path}"))
                    .await
                    .unwrap();
            assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);
            socket.send(WsMessage::text("ping")).await.unwrap();
            let echoed = socket.next().await.unwrap().unwrap();
            assert_eq!(echoed, WsMessage::text("ping"), "{path}");
        }
        let refused =
            tokio_tungstenite::connect_async(format!("ws://{address}/agent-permissions/catalog"))
                .await;
        match refused {
            Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
                assert_eq!(response.status(), StatusCode::NOT_FOUND);
            }
            other => panic!("expected a 404, got {other:?}"),
        }
        server.abort();
    }
}
