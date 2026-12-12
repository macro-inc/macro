//! An integration served from several endpoints (Macro Connect's Google:
//! Drive, Docs and Sheets, each its own MCP server on one grant), reached by
//! a session as one MCP server.
//!
//! The proxy answers the session's MCP handshake itself, lists every
//! endpoint's tools as one server's, and sends each `tools/call` to the
//! endpoint whose listing named its tool. Which endpoint serves which tool
//! is remembered per caller, account and connection ([`EndpointRoutes`]),
//! so a call after a listing goes straight to its endpoint; a call nobody
//! listed for lists first.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use tokio::time::Instant;

use serde_json::{Value, json};

use super::actor::{
    RATE_LIMITED, UNKNOWN_OUTCOME, json_response, listing_response, traced_exchange,
};
use super::*;
use crate::approval::ToolsCall;
use crate::model::{
    McpCaller, SessionGrant, TOOLS_CALL_METHOD, answered_initialize, json_rpc_method_not_found,
    json_rpc_result, peek_json_rpc, tool_error_result, tool_result_response,
};
use crate::ports::ActorMcpTransport;
use macro_user_id::user_id::MacroUserIdStr;

/// How long a listing's routes are trusted before a call lists again.
/// Measured on tokio's clock, so a test with a paused clock can age them.
pub(crate) const ROUTES_TTL: Duration = Duration::from_secs(10 * 60);

/// How many callers' routes are kept at once.
const ROUTES_CAPACITY: usize = 4096;

/// Where one listed tool is served: its endpoint, and its name there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Route {
    /// The endpoint's name.
    pub endpoint: String,
    /// The tool's name on that endpoint.
    pub tool: String,
}

/// Every endpoint's tools as one server's, and where each is served.
#[derive(Debug, PartialEq)]
pub(crate) struct Merged {
    /// The `tools/list` result.
    pub listing: Value,
    /// Each listed name's route.
    pub routes: BTreeMap<String, Route>,
}

/// Merge the listings of an integration's endpoints, given in the
/// integration's endpoint order, into one.
///
/// A tool name only one endpoint lists keeps its name. A name more than one
/// lists is listed once per endpoint as `<endpoint>_<name>`, so no endpoint's
/// tool hides another's and the same listings always merge the same way. A
/// name already taken (an endpoint listing `drive_search` beside two
/// `search`es) keeps the first and leaves the later out.
pub(crate) fn merge(listed: Vec<(String, Value)>) -> Merged {
    let mut listers: HashMap<String, usize> = HashMap::new();
    for (_, listing) in &listed {
        let mut seen = std::collections::HashSet::new();
        for tool in tools_of(listing) {
            if let Some(name) = tool["name"].as_str()
                && seen.insert(name)
            {
                *listers.entry(name.to_owned()).or_default() += 1;
            }
        }
    }
    let mut tools = Vec::new();
    let mut routes = BTreeMap::new();
    for (endpoint, listing) in listed {
        for mut tool in tools_of(&listing).iter().cloned() {
            let Some(name) = tool["name"].as_str().map(str::to_owned) else {
                continue;
            };
            let listed_as = if listers.get(&name).copied().unwrap_or_default() > 1 {
                format!("{endpoint}_{name}")
            } else {
                name.clone()
            };
            if routes.contains_key(&listed_as) {
                tracing::warn!(%endpoint, tool = %name, listed_as = %listed_as, "another endpoint's tool already has this name; leaving it out");
                continue;
            }
            tool["name"] = Value::String(listed_as.clone());
            routes.insert(
                listed_as,
                Route {
                    endpoint: endpoint.clone(),
                    tool: name,
                },
            );
            tools.push(tool);
        }
    }
    Merged {
        listing: json!({ "tools": tools }),
        routes,
    }
}

/// The tools a `tools/list` result lists.
fn tools_of(listing: &Value) -> &[Value] {
    listing["tools"].as_array().map_or(&[], Vec::as_slice)
}

/// Whose routes these are: one caller, acting as one account, through one
/// connection to one integration.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RoutesKey {
    caller: McpCaller,
    user: MacroUserIdStr<'static>,
    integration: String,
    /// The connection's credential identity (the connector's grant), so a
    /// reconnected account lists again.
    connection: String,
}

/// The routes each caller's last listing of a fanned integration found.
#[derive(Default)]
pub(crate) struct EndpointRoutes(std::sync::Mutex<HashMap<RoutesKey, Listed>>);

/// When a listing was made, and the routes it found.
type Listed = (Instant, Arc<BTreeMap<String, Route>>);

impl EndpointRoutes {
    fn get(&self, key: &RoutesKey) -> Option<Arc<BTreeMap<String, Route>>> {
        let routes = self.0.lock().ok()?;
        routes
            .get(key)
            .filter(|(listed, _)| listed.elapsed() < ROUTES_TTL)
            .map(|(_, routes)| Arc::clone(routes))
    }

    fn put(&self, key: RoutesKey, routes: BTreeMap<String, Route>) -> Arc<BTreeMap<String, Route>> {
        let routes = Arc::new(routes);
        if let Ok(mut kept) = self.0.lock() {
            if kept.len() >= ROUTES_CAPACITY {
                kept.retain(|_, (listed, _)| listed.elapsed() < ROUTES_TTL);
                if kept.len() >= ROUTES_CAPACITY {
                    kept.clear();
                }
            }
            kept.insert(key, (Instant::now(), Arc::clone(&routes)));
        }
        routes
    }
}

/// What a fanned integration's `tools/call` goes to.
pub(super) enum Routed {
    /// The endpoint serving the tool, and the request naming the tool as
    /// that endpoint does.
    To(Box<UpstreamCall>, Value),
    /// No endpoint lists the tool: what to tell the model.
    Unknown(String),
}

impl Routed {
    /// The endpoint the call goes to, where named.
    pub(super) fn endpoint(&self) -> Option<&str> {
        match self {
            Self::To(call, _) => call.endpoint(),
            Self::Unknown(_) => None,
        }
    }
}

fn routes_key(
    caller: McpCaller,
    user: &MacroUserIdStr<'static>,
    upstream: &UpstreamCall,
    destination: &McpDestination,
) -> RoutesKey {
    RoutesKey {
        caller,
        user: user.clone(),
        integration: match destination {
            McpDestination::Connected(slug) => slug.as_str().to_owned(),
            McpDestination::Custom(key) => format!("custom-{key}"),
            McpDestination::Macro => MACRO_SERVER_SLUG.to_owned(),
            McpDestination::Preview => "preview".to_owned(),
        },
        connection: upstream
            .signer()
            .map(|signer| signer.identity().to_owned())
            .unwrap_or_else(|| upstream.url().to_string()),
    }
}

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
{
    /// One `tools/list` or `tools/call` through `upstream` as `user`: as it
    /// is for one address; for a fanned integration, a listing across every
    /// endpoint, or a call sent to the endpoint that listed its tool.
    pub(super) async fn exchange_upstream(
        &self,
        transport: &dyn ActorMcpTransport,
        caller: McpCaller,
        user: MacroUserIdStr<'static>,
        upstream: UpstreamCall,
        destination: &McpDestination,
        request: Value,
    ) -> Result<Value, EgressError> {
        if upstream.fanned().is_none() {
            return traced_exchange(
                transport,
                self.audit.as_ref(),
                caller,
                user,
                upstream,
                destination,
                request,
            )
            .await;
        }
        if request["method"] == "tools/list" {
            return self
                .list_endpoints(transport, caller, &user, &upstream, destination)
                .await;
        }
        match self
            .route(transport, caller, &user, &upstream, destination, request)
            .await?
        {
            Routed::To(endpoint, request) => {
                traced_exchange(
                    transport,
                    self.audit.as_ref(),
                    caller,
                    user,
                    *endpoint,
                    destination,
                    request,
                )
                .await
            }
            Routed::Unknown(text) => Ok(tool_error_result(text)),
        }
    }

    /// Every endpoint's tools as one listing, remembering which endpoint
    /// serves each. An endpoint whose listing fails is left out; only every
    /// one failing is an error.
    pub(super) async fn list_endpoints(
        &self,
        transport: &dyn ActorMcpTransport,
        caller: McpCaller,
        user: &MacroUserIdStr<'static>,
        upstream: &UpstreamCall,
        destination: &McpDestination,
    ) -> Result<Value, EgressError> {
        let endpoints = upstream.fanned().unwrap_or_default();
        let listings = futures::future::join_all(endpoints.iter().enumerate().map(
            |(index, endpoint)| async move {
                let name = endpoint
                    .endpoint()
                    .map_or_else(|| format!("endpoint{index}"), str::to_owned);
                let listed = traced_exchange(
                    transport,
                    self.audit.as_ref(),
                    caller,
                    user.clone(),
                    endpoint.clone(),
                    destination,
                    json!({"jsonrpc": "2.0", "id": 0, "method": "tools/list"}),
                )
                .await;
                (name, listed)
            },
        ))
        .await;
        let mut listed = Vec::new();
        let mut failure = None;
        for (name, listing) in listings {
            match listing {
                Ok(listing) => listed.push((name, listing)),
                Err(error) => {
                    tracing::warn!(endpoint = %name, error = %error, "could not list one of the integration's endpoints; leaving its tools out");
                    failure = Some(error);
                }
            }
        }
        if let (true, Some(error)) = (listed.is_empty(), failure) {
            return Err(error);
        }
        let merged = merge(listed);
        self.routes.put(
            routes_key(caller, user, upstream, destination),
            merged.routes,
        );
        Ok(merged.listing)
    }

    /// Where `request`, a `tools/call` on a fanned integration, goes: the
    /// endpoint whose listing named its tool, listing first when this
    /// caller has no current listing that names it.
    pub(super) async fn route(
        &self,
        transport: &dyn ActorMcpTransport,
        caller: McpCaller,
        user: &MacroUserIdStr<'static>,
        upstream: &UpstreamCall,
        destination: &McpDestination,
        mut request: Value,
    ) -> Result<Routed, EgressError> {
        let Some(endpoints) = upstream.fanned() else {
            return Ok(Routed::To(Box::new(upstream.clone()), request));
        };
        let name = request["params"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let key = routes_key(caller, user, upstream, destination);
        let route = match self
            .routes
            .get(&key)
            .and_then(|routes| routes.get(&name).cloned())
        {
            Some(route) => Some(route),
            None => {
                self.list_endpoints(transport, caller, user, upstream, destination)
                    .await?;
                self.routes
                    .get(&key)
                    .and_then(|routes| routes.get(&name).cloned())
            }
        };
        let Some(route) = route else {
            return Ok(Routed::Unknown(format!(
                "No tool named {name} is available here; list the tools again."
            )));
        };
        let Some(endpoint) = endpoints
            .iter()
            .find(|endpoint| endpoint.endpoint() == Some(route.endpoint.as_str()))
        else {
            return Ok(Routed::Unknown(format!(
                "{name} is no longer available here; list the tools again."
            )));
        };
        tracing::debug!(tool = %name, endpoint = %route.endpoint, "routing a call to the endpoint that listed its tool");
        request["params"]["name"] = Value::String(route.tool);
        Ok(Routed::To(Box::new(endpoint.clone()), request))
    }
}

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
where
    Sessions: SessionAuthority + 'static,
    Approvals: OwnerApprovals,
{
    /// A sandbox's request to a fanned integration, answered here: there is
    /// no one upstream to forward it to.
    ///
    /// `initialize` and `ping` are answered for the integration, its
    /// notifications accepted (a cancelled call withdrawn from its hold),
    /// `tools/list` lists every endpoint's tools, and `tools/call` goes to
    /// the endpoint that listed its tool, held for the owner first when it
    /// must be. The GET event stream and DELETE are refused: the proxy
    /// opens no MCP session of its own, so there is none to stream or end.
    pub(super) async fn serve_fanned(
        &self,
        token: &SessionToken,
        grant: &SessionGrant,
        destination: &McpDestination,
        upstream: UpstreamCall,
        request: ProxyRequest,
    ) -> Result<ProxyResponse, EgressError> {
        if *request.method() != Method::POST {
            let mut refused = ProxyResponse::new(full_body(bytes::Bytes::new()));
            *refused.status_mut() = http::StatusCode::METHOD_NOT_ALLOWED;
            refused
                .headers_mut()
                .insert(http::header::ALLOW, http::HeaderValue::from_static("POST"));
            return Ok(refused);
        }
        let (parts, bytes) = read_mcp_body(request).await?;
        let Some(rpc) = peek_json_rpc(&bytes) else {
            if let Some(request_id) = cancelled_request_id(&bytes) {
                self.approvals.withdraw(grant.session, &request_id).await?;
            }
            let mut accepted = ProxyResponse::new(full_body(bytes::Bytes::new()));
            *accepted.status_mut() = http::StatusCode::ACCEPTED;
            return Ok(accepted);
        };
        let name = match destination {
            McpDestination::Connected(slug) => grant.display_name(slug),
            _ => "MCP server".to_owned(),
        };
        let value: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        match rpc.method.as_str() {
            "initialize" => Ok(json_rpc_result(rpc.id, answered_initialize(&value, &name))),
            "ping" => Ok(json_rpc_result(rpc.id, json!({}))),
            "tools/list" => {
                let transport = self.transport()?;
                let listing = self
                    .list_endpoints(
                        transport.as_ref(),
                        McpCaller::of(grant),
                        &grant.owner,
                        &upstream,
                        destination,
                    )
                    .await?;
                listing_response(rpc.id, listing, destination)
            }
            TOOLS_CALL_METHOD => {
                self.call_fanned(
                    token,
                    grant,
                    destination,
                    &name,
                    upstream,
                    parts,
                    bytes,
                    value,
                )
                .await
            }
            _ => Ok(json_rpc_method_not_found(rpc.id)),
        }
    }

    /// The owner's `tools/call` on a fanned integration: routed to its
    /// endpoint, held for the owner when the call needs their say-so (a
    /// write the endpoint's owner confirms is keyed by integration and
    /// endpoint, so reaching Drive through `google` still asks), then sent.
    #[expect(
        clippy::too_many_arguments,
        reason = "one request's parts, passed through"
    )]
    async fn call_fanned(
        &self,
        token: &SessionToken,
        grant: &SessionGrant,
        destination: &McpDestination,
        name: &str,
        upstream: UpstreamCall,
        parts: http::request::Parts,
        bytes: bytes::Bytes,
        value: Value,
    ) -> Result<ProxyResponse, EgressError> {
        let id = value["id"].clone();
        let transport = self.transport()?;
        let caller = McpCaller::of(grant);
        let (endpoint, request) = match self
            .route(
                transport.as_ref(),
                caller,
                &grant.owner,
                &upstream,
                destination,
                value,
            )
            .await?
        {
            Routed::To(endpoint, request) => (*endpoint, request),
            Routed::Unknown(text) => return Ok(tool_result_response(id, text)),
        };
        let server_slug = match destination {
            McpDestination::Connected(slug) => slug.as_str().to_owned(),
            McpDestination::Custom(key) => format!("custom-{key}"),
            McpDestination::Macro | McpDestination::Preview => MACRO_SERVER_SLUG.to_owned(),
        };
        let exchange = FannedExchange {
            transport,
            audit: self.audit.clone(),
            caller,
            owner: grant.owner.clone(),
            endpoint,
            destination: destination.clone(),
            request,
        };
        let held = ToolsCall::parse(&bytes).and_then(|call| {
            let prompter = grant
                .approval_prompter(&server_slug, exchange.endpoint.endpoint(), &call.name)?
                .clone();
            Some((call, prompter))
        });
        let Some((call, prompter)) = held else {
            return exchange.send().await;
        };
        let sessions = Arc::clone(&self.sessions);
        let token = SessionToken::new(token.as_str());
        let original_turn = grant.prompter.clone();
        let request_id = call.id.clone();
        self.approvals
            .hold(HeldCall {
                session: grant.session,
                owner: grant.owner.clone(),
                prompter,
                server_slug,
                server_name: name.to_owned(),
                call,
                request: ProxyRequest::from_parts(parts, full_body(bytes)),
                forward: Box::new(move |_request| {
                    Box::pin(async move {
                        let current = sessions.authorize(&token).await?;
                        if current.prompter != original_turn {
                            return Ok(tool_result_response(
                                request_id,
                                "The original turn ended; this tool did not run.".into(),
                            ));
                        }
                        exchange.send().await
                    })
                }),
            })
            .await
    }

    fn transport(&self) -> Result<Arc<dyn ActorMcpTransport>, EgressError> {
        self.actor_mcp
            .clone()
            .ok_or(EgressError::Unauthenticated("actor transport unavailable"))
    }
}

/// A routed call on a fanned integration, ready to send now or once it is
/// approved.
struct FannedExchange {
    transport: Arc<dyn ActorMcpTransport>,
    audit: Option<Arc<dyn integrations_core::served::AuditSink>>,
    caller: McpCaller,
    owner: MacroUserIdStr<'static>,
    endpoint: UpstreamCall,
    destination: McpDestination,
    request: Value,
}

impl FannedExchange {
    /// Send it, the answer as the JSON-RPC response the sandbox reads. A
    /// call that could not run is an `isError` result saying why.
    async fn send(self) -> Result<ProxyResponse, EgressError> {
        let id = self.request["id"].clone();
        match traced_exchange(
            self.transport.as_ref(),
            self.audit.as_ref(),
            self.caller,
            self.owner,
            self.endpoint,
            &self.destination,
            self.request,
        )
        .await
        {
            Ok(result) => json_response(&json!({"jsonrpc": "2.0", "id": id, "result": result})),
            Err(EgressError::RateLimited { .. }) => {
                Ok(tool_result_response(id, RATE_LIMITED.into()))
            }
            Err(error) => {
                tracing::warn!(?error, "a fanned integration's call failed");
                Ok(tool_result_response(id, UNKNOWN_OUTCOME.into()))
            }
        }
    }
}
