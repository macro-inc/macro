//! [`EdgeClient`]: the inbound port traits implemented over HTTP, by sending
//! each call to `connector_inbound`'s routers in process (`oneshot`, no
//! sockets). A suite written against `Connect`, `Connections`, `Proxy`,
//! `HostedFlow` and `Housekeeping` runs on it unchanged, so the same cases
//! prove the edge and the core together.
//!
//! How each call crosses the edge:
//!
//! - `Connect` and `Connections`: the private router's JSON routes, each with
//!   a Macro token minted for the user the call acts for ([`IssueTokens`]).
//!   `providers` takes no user, so it acts for [`PROVIDERS_CALLER`].
//!   `confirm` posts `{"code": …}` to `/sessions/{id}/confirm`.
//! - `Proxy`: the proxy route, the request as-is; an absolute URI becomes
//!   the route's path plus a `Base-Url-Override` with its scheme and
//!   authority. The response streams back untouched.
//! - `HostedFlow`: a browser's requests on the public router. The HTML the
//!   edge renders is read back into a `Screen` (see [`screen`]).
//! - `Housekeeping` has no route: it goes straight to the core.
//!
//! Every answer the edge marks with `connector-error` comes back as its
//! `Error` (a hosted error page keeps only its kind: see `service_error`).
//! A route miss (an unmarked 404 or 405) is `NotFound`; on the proxy an
//! unmarked 404 is the provider's own and comes back as a response. Any
//! other unmarked answer that isn't what the route promises is a defect in
//! the edge, and panics with what came back.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use bytes::Bytes;
use connector_core::catalog::DefinitionCatalog;
use connector_core::model::{
    Body, BoxError, Caller, ConnectOptions, ConnectSession, ConnectTarget, Connection,
    ConnectionId, ERROR_HEADER, Error, Field, Input, MacroUserId, Provider, Result, Screen,
    SessionId, SessionOutcome, Step,
};
use connector_core::ports::inbound::{Connect, Connections, HostedFlow, Housekeeping, Proxy};
use connector_core::ports::outbound::MacroTokens;
use connector_core::service::{ConnectorService, INSTALLED_PATH, ServiceConfig};
use connector_inbound::{ClientMetadata, EdgeState, private_router, public_router};
use connector_testkit::adapters::TestMacroTokens;
use connector_testkit::world::{
    CALLBACK_PATH, CLIENT_METADATA_PATH, CLIENT_PARTITIONS_PATH,
    ClientMetadata as ClientMetadataDocument, Env, Implementation, Inbound,
};
use http::{Method, StatusCode, header};
use http_body_util::BodyExt;
use serde::de::DeserializeOwned;
use serde_json::json;
use tower::ServiceExt;
use url::Url;

use crate::api::{Reply, read};
use crate::browser::unescape;

#[cfg(test)]
mod test;

/// The proxy route's base-URL override header (as `connector_inbound` names it).
const BASE_URL_OVERRIDE: &str = "base-url-override";

/// `Invalid`'s message as read back from a hosted error page, which shows
/// fixed text instead of the service's message.
pub const HOSTED_INVALID: &str = "(a hosted error page: the message isn't shown)";

/// Who `Connect::providers` acts for: the route needs a Macro user, the
/// port names none.
/// (`World::user` of this, `providers-caller@example.com`).
pub const PROVIDERS_CALLER: &str = "providers-caller";

/// Mints a Macro token the edge's `MacroTokens` accepts for a user.
pub trait IssueTokens: Send + Sync {
    /// A fresh token naming `user`.
    fn issue(&self, user: &MacroUserId) -> String;
    /// A fresh token naming `caller`: its user, agent, routine and token ID.
    fn issue_caller(&self, caller: &Caller) -> String;
}

impl IssueTokens for TestMacroTokens {
    fn issue(&self, user: &MacroUserId) -> String {
        TestMacroTokens::issue(self, user)
    }
    fn issue_caller(&self, caller: &Caller) -> String {
        TestMacroTokens::issue_caller(self, caller)
    }
}

/// Every inbound port over HTTP: see the [module docs](self).
pub struct EdgeClient {
    private: axum::Router,
    public: axum::Router,
    tokens: Arc<dyn IssueTokens>,
    housekeeping: Arc<dyn Housekeeping>,
    config: ServiceConfig,
    /// Text of every answer the edge gave, for canary scans.
    exits: Mutex<Vec<String>>,
}

impl EdgeClient {
    /// The routers over `service` with `verify` checking Macro tokens, and
    /// `issue` minting the ones it accepts. `config` is the service's: the
    /// client needs its public origin (the `Host` of hosted pages) and the
    /// origins a flow ends on (to tell `Done` from a step's redirect).
    pub fn new<S>(
        service: Arc<S>,
        verify: Arc<dyn MacroTokens>,
        issue: Arc<dyn IssueTokens>,
        config: ServiceConfig,
    ) -> Self
    where
        S: Connect + Connections + Proxy + HostedFlow + Housekeeping + ClientMetadata + 'static,
    {
        let state = EdgeState::new(service.clone(), verify);
        EdgeClient {
            private: private_router(state.clone()),
            public: public_router(state),
            tokens: issue,
            housekeeping: service,
            config,
            exits: Mutex::new(Vec::new()),
        }
    }

    /// [`EdgeClient::new`] with the testkit's token issuer on both sides.
    pub fn with_test_tokens<S>(
        service: Arc<S>,
        tokens: Arc<TestMacroTokens>,
        config: ServiceConfig,
    ) -> Self
    where
        S: Connect + Connections + Proxy + HostedFlow + Housekeeping + ClientMetadata + 'static,
    {
        EdgeClient::new(service, tokens.clone(), tokens, config)
    }

    /// Everything the edge answered so far (status, headers, whole bodies
    /// except streamed proxy bodies), for canary scans; `confirm` codes in
    /// URLs hidden, as the testkit's notes hide them.
    pub fn exits(&self) -> Vec<String> {
        self.exits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn note(&self, what: &str, reply: &Reply) {
        self.exits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(crate::leaks::hide_confirm(&format!(
                "{what}: {} {:?} {} {:?}",
                reply.status,
                reply.headers,
                reply.text(),
                reply.broke
            )));
    }

    /// The Client ID Metadata Document `host` serves, fetched with a GET on
    /// the public router as an authorization server would: the shared one
    /// when `partition` is `None`, else `/v1/oauth/clients/{partition}/…`.
    pub async fn document(&self, host: &str, partition: Option<&str>) -> Result<Bytes> {
        let route = match partition {
            None => CLIENT_METADATA_PATH.to_owned(),
            Some(p) => format!("{}/client-metadata.json", path(CLIENT_PARTITIONS_PATH, p)),
        };
        let req = http::Request::get(route)
            .header(header::HOST, host)
            .body(axum::body::Body::empty())
            .map_err(|e| Error::Invalid(format!("not a host a request takes: {e}")))?;
        let reply = self.public(req).await;
        if let Some(error) = service_error(&reply) {
            return Err(error);
        }
        match reply.status {
            StatusCode::OK => Ok(reply.body),
            _ => Err(unmarked(&reply)),
        }
    }

    async fn private(&self, req: http::Request<axum::body::Body>) -> Reply {
        let res = self
            .private
            .clone()
            .oneshot(req)
            .await
            .unwrap_or_else(|e| match e {});
        let reply = read(res).await;
        self.note("private", &reply);
        reply
    }

    async fn public(&self, req: http::Request<axum::body::Body>) -> Reply {
        let res = self
            .public
            .clone()
            .oneshot(req)
            .await
            .unwrap_or_else(|e| match e {});
        let reply = read(res).await;
        self.note("public", &reply);
        reply
    }

    /// `method path` on the private router as `user`, with a JSON body.
    async fn as_user(
        &self,
        user: &MacroUserId,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Reply {
        let mut builder = http::Request::builder().method(method).uri(path).header(
            header::AUTHORIZATION,
            format!("Bearer {}", self.tokens.issue(user)),
        );
        let body = match body {
            Some(json) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                axum::body::Body::from(json.to_string())
            }
            None => axum::body::Body::empty(),
        };
        let req = builder
            .body(body)
            .unwrap_or_else(|e| panic!("a request to {path}: {e}"));
        self.private(req).await
    }

    /// The hosted page's URL for `session` on the public origin.
    fn hosted_page(&self, session: &SessionId) -> Url {
        let mut url = self.config.public_origin.clone();
        url.set_query(None);
        url.set_fragment(None);
        url.set_path("/connect");
        push_segment(&mut url, &session.0);
        url
    }

    /// Reads a hosted answer back into the `Screen` the edge rendered.
    fn screen(&self, reply: &Reply) -> Result<Screen> {
        if let Some(error) = service_error(reply) {
            return Err(error);
        }
        screen(reply, &self.config)
    }
}

/// `url` with one more path segment, percent-encoded so the route gets it
/// back as one value.
fn push_segment(url: &mut Url, segment: &str) {
    if let Ok(mut segments) = url.path_segments_mut() {
        segments.push(segment);
    }
}

/// A private-router path: `prefix` then `segment` as one encoded segment.
fn path(prefix: &str, segment: &str) -> String {
    let mut url = Url::parse("http://edge.invalid/").unwrap_or_else(|e| panic!("{e}"));
    url.set_path(prefix);
    push_segment(&mut url, segment);
    url.path().to_owned()
}

fn path_and_query(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_owned(),
    }
}

fn host(url: &Url) -> String {
    let name = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{name}:{port}"),
        None => name.to_owned(),
    }
}

/// The service's error if the edge marked the answer as one. The private
/// routes send the `Error` as JSON; the hosted pages send a page with fixed
/// text, so only the `connector-error` kind (and `Retry-After`) survives:
/// `Invalid`'s message reads back as [`HOSTED_INVALID`], and `NeedsReauth`
/// and `MissingScope` come back with empty payloads.
fn service_error(reply: &Reply) -> Option<Error> {
    let kind = reply.header(ERROR_HEADER)?;
    if let Ok(error) = serde_json::from_slice(&reply.body) {
        return Some(error);
    }
    Some(match kind {
        "not_found" => Error::NotFound,
        "invalid" => Error::Invalid(HOSTED_INVALID.to_owned()),
        "unavailable" => Error::Unavailable,
        "rate_limited" => Error::RateLimited {
            retry_after_secs: reply
                .header(header::RETRY_AFTER.as_str())
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| panic!("rate_limited without Retry-After: {reply:?}")),
        },
        "needs_reauth" => Error::NeedsReauth(ConnectionId(String::new())),
        "missing_scope" => Error::MissingScope { needed: Vec::new() },
        other => panic!(
            "a {} marked {ERROR_HEADER}: {other} with neither an Error body nor a known kind: {}",
            reply.status,
            reply.text()
        ),
    })
}

/// An answer the router gave without reaching a handler: an unmatched route
/// (an ID that makes the path name no route, e.g. an empty one) is the
/// service's `NotFound`. Anything else unmarked and unsuccessful is a defect.
fn unmarked(reply: &Reply) -> Error {
    match reply.status {
        StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => Error::NotFound,
        status => panic!(
            "the edge answered {status} without {ERROR_HEADER}: {}",
            reply.text()
        ),
    }
}

/// A 2xx answer's JSON body as `T`, else the service's error.
fn json<T: DeserializeOwned>(reply: &Reply) -> Result<T> {
    if let Some(error) = service_error(reply) {
        return Err(error);
    }
    if !reply.status.is_success() {
        return Err(unmarked(reply));
    }
    Ok(serde_json::from_slice(&reply.body).unwrap_or_else(|e| {
        panic!(
            "a {} whose body is not the route's JSON ({e}): {}",
            reply.status,
            reply.text()
        )
    }))
}

/// What the browser was shown, as the `Screen` behind it.
///
/// - A 303, or a page that navigates by meta refresh (the edge's answer to
///   a form post), is a redirect. It is `Done` when it leaves for an origin
///   a flow ends on (`callback_origins`: Macro's web app) or for the
///   service's own installed page; any other redirect is `Step(Redirect)`.
///   The edge renders both the same way, so the target is all there is to go
///   on.
/// - A 200 page with a form is `Step(Form)`: each field's name, label,
///   whether it is a password and its note. `Field::config` is not rendered
///   (a browser never needs it), so it reads back `false`.
pub fn screen(reply: &Reply, config: &ServiceConfig) -> Result<Screen> {
    if let Some(url) = crate::browser::next_url(reply) {
        return Ok(if ends_flow(&url, config) {
            Screen::Done { redirect: url }
        } else {
            Screen::Step(Step::Redirect(url))
        });
    }
    if reply.status != StatusCode::OK {
        return Err(unmarked(reply));
    }
    let text = reply.text();
    assert!(
        text.contains("<form"),
        "a hosted page with neither a redirect nor a form: {text}"
    );
    Ok(Screen::Step(Step::Form(fields(&text))))
}

/// Whether a redirect to `url` is the end of the flow.
fn ends_flow(url: &Url, config: &ServiceConfig) -> bool {
    let to_callback = config
        .callback_origins
        .iter()
        .any(|o| o.origin() == url.origin());
    let service_origins = std::iter::once(&config.public_origin)
        .chain(config.alias_origins.iter().map(|a| &a.origin));
    let to_installed = url.path() == INSTALLED_PATH
        && service_origins
            .into_iter()
            .any(|o| o.origin() == url.origin());
    to_callback || to_installed
}

/// The fields of the edge's form page (`templates/form.html`), in order.
fn fields(html: &str) -> Vec<Field> {
    lazy_regex::regex!(
        r#"(?s)<label for="field-\d+">(.*?)</label>\s*<input id="field-\d+" name="([^"]*)" type="(password|text)"[^>]*>(?:\s*<p class="note">(.*?)</p>)?"#
    )
    .captures_iter(html)
    .map(|c| Field {
        name: unescape(c.get(2).map_or("", |m| m.as_str())),
        label: unescape(c.get(1).map_or("", |m| m.as_str())),
        secret: c.get(3).is_some_and(|m| m.as_str() == "password"),
        config: false,
        note: c.get(4).map(|m| unescape(m.as_str())),
    })
    .collect()
}

#[async_trait]
impl Connect for EdgeClient {
    async fn providers(&self) -> Result<Vec<Provider>> {
        let caller = connector_testkit::World::user(PROVIDERS_CALLER);
        json(&self.as_user(&caller, Method::GET, "/providers", None).await)
    }

    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> Result<ConnectSession> {
        let mut body = json!(opts);
        let route = match &target {
            ConnectTarget::Provider(id) => path("/connect", &id.0),
            ConnectTarget::McpServer(url) => {
                body["mcp_server"] = json!(url);
                "/connect".to_owned()
            }
        };
        json(&self.as_user(user, Method::POST, &route, Some(body)).await)
    }

    async fn session(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        json(
            &self
                .as_user(user, Method::GET, &path("/sessions", &id.0), None)
                .await,
        )
    }

    async fn confirm(&self, user: &MacroUserId, id: &SessionId, code: &str) -> Result<Connection> {
        let route = format!("{}/confirm", path("/sessions", &id.0));
        json(
            &self
                .as_user(user, Method::POST, &route, Some(json!({ "code": code })))
                .await,
        )
    }
}

#[async_trait]
impl Connections for EdgeClient {
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        json(&self.as_user(user, Method::GET, "/connections", None).await)
    }

    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<Connection> {
        json(
            &self
                .as_user(user, Method::GET, &path("/connections", &id.0), None)
                .await,
        )
    }

    async fn disconnect(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
    ) -> Result<connector_core::model::RevokeOutcome> {
        #[derive(serde::Deserialize)]
        struct Disconnected {
            revoke: connector_core::model::RevokeOutcome,
        }
        let reply = self
            .as_user(user, Method::DELETE, &path("/connections", &id.0), None)
            .await;
        json::<Disconnected>(&reply).map(|d| d.revoke)
    }
}

#[async_trait]
impl Proxy for EdgeClient {
    async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        self.call_as(&Caller::user(user.clone()), id, req).await
    }

    /// The proxy route with a token minted for `caller`.
    async fn call_as(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        let (parts, body) = req.into_parts();
        let path_and_query = match parts.uri.path_and_query().map(|p| p.as_str()) {
            None | Some("") => "/",
            Some(p) => p,
        };
        let path_and_query = if path_and_query.starts_with('/') {
            path_and_query.to_owned()
        } else {
            format!("/{path_and_query}")
        };
        let mut builder = http::Request::builder().method(parts.method).uri(format!(
            "{}/proxy{path_and_query}",
            path("/connections", &id.0)
        ));
        for (name, value) in &parts.headers {
            // The route's `Authorization` is the Macro token; the port
            // replaces the caller's anyway.
            if name != header::AUTHORIZATION {
                builder = builder.header(name, value);
            }
        }
        if let (Some(scheme), Some(authority)) = (parts.uri.scheme(), parts.uri.authority()) {
            builder = builder.header(BASE_URL_OVERRIDE, format!("{scheme}://{authority}"));
        }
        builder = builder.header(
            header::AUTHORIZATION,
            format!("Bearer {}", self.tokens.issue_caller(caller)),
        );
        let req = builder
            .body(axum::body::Body::from(body))
            .map_err(|e| Error::Invalid(format!("not a request the proxy route takes: {e}")))?;

        let res = self
            .private
            .clone()
            .oneshot(req)
            .await
            .unwrap_or_else(|e| match e {});
        if res.headers().contains_key(ERROR_HEADER) || res.status() == StatusCode::NOT_FOUND {
            // The service's error (or a path that routes nowhere): whole.
            let reply = read(res).await;
            self.note("proxy", &reply);
            return match service_error(&reply) {
                Some(error) => Err(error),
                None => {
                    // The provider's own 404 has no marker either: give it back.
                    Ok(reply_response(reply))
                }
            };
        }
        self.exits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("proxy head: {} {:?}", res.status(), res.headers()));
        let (head, body) = res.into_parts();
        let body: Body = body.map_err(|e| -> BoxError { Box::new(e) }).boxed_unsync();
        Ok(http::Response::from_parts(head, body))
    }
}

/// A read answer as a response again, its body in one frame.
fn reply_response(reply: Reply) -> http::Response<Body> {
    let mut res = http::Response::new(
        http_body_util::Full::new(reply.body)
            .map_err(|e| -> BoxError { match e {} })
            .boxed_unsync(),
    );
    *res.status_mut() = reply.status;
    *res.headers_mut() = reply.headers;
    res
}

#[async_trait]
impl HostedFlow for EdgeClient {
    async fn page(&self, session: &SessionId, input: Input) -> Result<Screen> {
        let url = self.hosted_page(session);
        let builder = http::Request::builder()
            .uri(path_and_query(&url))
            .header(header::HOST, host(&url));
        let req = match input {
            Input::Start => builder.method(Method::GET).body(axum::body::Body::empty()),
            Input::Form(values) => {
                let body: String = url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(values.iter().map(|(k, v)| (k, &v.0)))
                    .finish();
                builder
                    .method(Method::POST)
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(axum::body::Body::from(body))
            }
            // No route takes a callback for a named session: a browser
            // comes back to the callback URL, which `callback` is.
            Input::Callback(_) => {
                return Err(Error::Invalid(
                    "a callback arrives at the callback URL, not the page".into(),
                ));
            }
        }
        .unwrap_or_else(|e| panic!("a hosted page request: {e}"));
        let reply = self.public(req).await;
        self.screen(&reply)
    }

    async fn callback(&self, query: BTreeMap<String, String>) -> Result<Screen> {
        let mut url = self.config.public_origin.clone();
        url.set_path(CALLBACK_PATH);
        url.set_fragment(None);
        url.set_query(None);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(&query);
        }
        let req = http::Request::get(path_and_query(&url))
            .header(header::HOST, host(&url))
            .body(axum::body::Body::empty())
            .unwrap_or_else(|e| panic!("a callback request: {e}"));
        let reply = self.public(req).await;
        self.screen(&reply)
    }
}

#[async_trait]
impl ClientMetadataDocument for EdgeClient {
    async fn document(&self, host: &str, partition: Option<&str>) -> Result<Bytes> {
        EdgeClient::document(self, host, partition).await
    }
}

/// The testkit's suites over HTTP: on each environment, the core as
/// `services/connector_service` builds it (`DefinitionCatalog` of the
/// environment's definitions, `ConnectorService` on its outbound fakes and
/// config) behind `connector_inbound`'s routers, with the environment's
/// `TestMacroTokens` minting and verifying Macro tokens, driven through an
/// [`EdgeClient`].
#[derive(Clone, Copy, Debug, Default)]
pub struct OverHttp;

impl OverHttp {
    /// The client [`OverHttp`] builds, for tests that also read
    /// [`EdgeClient::exits`].
    pub fn client(env: &Env) -> Arc<EdgeClient> {
        let catalog = Arc::new(DefinitionCatalog::new(env.defs(), env.catalog_env()));
        let service = Arc::new(ConnectorService::new(
            env.ports(),
            catalog,
            env.config.clone(),
        ));
        Arc::new(EdgeClient::with_test_tokens(
            service,
            env.tokens.clone(),
            env.config.clone(),
        ))
    }
}

#[async_trait]
impl Implementation for OverHttp {
    async fn build(&self, env: &Env) -> Inbound {
        Inbound::of(OverHttp::client(env))
    }
}

/// No route: the scheduler calls the core in-process, and so does this.
#[async_trait]
impl Housekeeping for EdgeClient {
    async fn refresh_due(&self, horizon_secs: u64, limit: usize) -> Result<usize> {
        self.housekeeping.refresh_due(horizon_secs, limit).await
    }

    async fn expire_sessions(&self) -> Result<usize> {
        self.housekeeping.expire_sessions().await
    }
}
