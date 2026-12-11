//! The service itself: verify, resolve, stamp, forward.

use std::sync::Arc;

use http::header::AUTHORIZATION;
use http::{Method, Uri};
use http_body_util::{BodyExt, Full};

use crate::approval::{
    HeldCall, MACRO_SERVER_SLUG, OwnerApprovals, RefuseHeldCalls, ToolsCall, spends_owner_access,
};
use crate::error::EgressError;
use crate::model::{
    ConnectorCall, EgressTarget, MAX_MCP_REQUEST_BYTES, McpCaller, McpDestination, McpResolution,
    ProxyRequest, ProxyResponse, SessionToken, TOOLS_CALL_METHOD, UpstreamCall,
    answered_initialize, calls_connect_tool, connect_prompt_listing, connected_since_listing_text,
    content_type, disconnected_text, ensure_method_allowed, is_event_stream,
    json_rpc_method_not_found, json_rpc_result, not_available_text, not_connected_text,
    peek_json_rpc, sanitize_request_headers, sanitize_response_headers, tool_result_response,
};
use crate::observed_body::{ObservedBody, StreamIdentity};
use crate::ports::{Forwarder, GithubTokens, McpCredentials, SessionAuthority};
use integrations_core::models::RequestSigner;

#[cfg(test)]
mod test;

/// Proxy one request on a sandbox's behalf.
pub trait EgressService: Send + Sync {
    /// Verify `token`, resolve `target` against the session owner's own
    /// connections, and pass `request` through with the upstream credential
    /// stamped on in place of the sandbox's.
    fn proxy(
        &self,
        token: &SessionToken,
        target: EgressTarget,
        request: ProxyRequest,
    ) -> impl Future<Output = Result<ProxyResponse, EgressError>> + Send;
}

/// MCP exchanges for an in-process caller, such as a code execution's
/// connected-app route, that authorized its request against the session
/// itself rather than presenting the session's token.
pub trait SessionMcpExchange: Send + Sync {
    /// The session's grant, read by id. Refuses a closed session.
    fn session_grant(
        &self,
        session: crate::model::AgentSessionId,
    ) -> impl Future<Output = Result<crate::model::SessionGrant, EgressError>> + Send;

    /// One `tools/list` or `tools/call` on a connected app or custom server
    /// as `user`, an account the caller already settled the call may spend.
    /// Returns the MCP `result` payload.
    fn exchange_as(
        &self,
        grant: &crate::model::SessionGrant,
        user: &macro_user_id::user_id::MacroUserIdStr<'static>,
        destination: &McpDestination,
        request: serde_json::Value,
    ) -> impl Future<Output = Result<serde_json::Value, EgressError>> + Send;
}

/// MCP exchanges for an account acting for itself, outside any session: an
/// agent teammate, whose scripts call with its own key. It reaches every app
/// and custom server it has connected, and nothing else: no Macro server, no
/// preview, nobody else's connections. Nothing is held for approval, since
/// the account spends only its own access.
pub trait AccountMcpExchange: Send + Sync {
    /// One `tools/list` or `tools/call` on one of `user`'s own connected
    /// apps or custom servers. Returns the MCP `result` payload; a call that
    /// could not run is an `isError` result saying why, except a rate limit,
    /// which is [`EgressError::RateLimited`] for the caller to pace.
    fn exchange_own(
        &self,
        user: &macro_user_id::user_id::MacroUserIdStr<'static>,
        destination: &McpDestination,
        request: serde_json::Value,
    ) -> impl Future<Output = Result<serde_json::Value, EgressError>> + Send;
}

/// The service, over its ports.
///
/// Held tool calls are refused until [`Self::with_owner_approvals`] says how
/// to ask the owner, so a proxy wired without approvals fails closed.
pub struct EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals = RefuseHeldCalls> {
    sessions: Arc<Sessions>,
    credentials: Credentials,
    tokens: Tokens,
    forward: Arc<Forward>,
    preview_mcp: Option<(url::Url, bool)>,
    approvals: Approvals,
    actor_mcp: Option<Arc<dyn crate::ports::ActorMcpTransport>>,
    audit: Option<Arc<dyn integrations_core::served::AuditSink>>,
    /// Which endpoint of a fanned integration serves each listed tool.
    routes: Arc<fanout::EndpointRoutes>,
}

impl<Sessions, Credentials, Tokens, Forward>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward>
where
    Sessions: SessionAuthority,
    Credentials: McpCredentials,
    Tokens: GithubTokens,
    Forward: Forwarder,
{
    /// Configure the fixed internal preview MCP destination. Cleartext is local-only.
    pub fn with_preview_mcp(
        mut self,
        url: url::Url,
        local_cleartext: bool,
    ) -> Result<Self, EgressError> {
        if !local_cleartext {
            crate::model::UpstreamCall::bearer(
                url.clone(),
                crate::model::BearerToken::new("validation"),
            )?;
        }
        self.preview_mcp = Some((url, local_cleartext));
        Ok(self)
    }

    /// Build the service over its adapters.
    pub fn new(
        sessions: Sessions,
        credentials: Credentials,
        tokens: Tokens,
        forward: Forward,
    ) -> Self {
        Self {
            sessions: Arc::new(sessions),
            credentials,
            tokens,
            forward: Arc::new(forward),
            preview_mcp: None,
            approvals: RefuseHeldCalls,
            actor_mcp: None,
            audit: None,
            routes: Arc::default(),
        }
    }
}

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
{
    /// Enable explicit actor selection for model-facing MCP tools.
    pub fn with_actor_mcp(mut self, transport: Arc<dyn crate::ports::ActorMcpTransport>) -> Self {
        self.actor_mcp = Some(transport);
        self
    }

    /// Record each MCP exchange forwarded through a connection to `audit`,
    /// with who served it: the connectors' sink, so one sink sees every
    /// call.
    #[must_use]
    pub fn with_audit(mut self, audit: Arc<dyn integrations_core::served::AuditSink>) -> Self {
        self.audit = Some(audit);
        self
    }

    /// Hold the tool calls of turns somebody other than the owner prompted
    /// with `approvals`.
    pub fn with_owner_approvals<Next>(
        self,
        approvals: Next,
    ) -> EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Next> {
        EgressServiceImpl {
            sessions: self.sessions,
            credentials: self.credentials,
            tokens: self.tokens,
            forward: self.forward,
            preview_mcp: self.preview_mcp,
            approvals,
            actor_mcp: self.actor_mcp,
            audit: self.audit,
            routes: self.routes,
        }
    }
}

impl<Sessions, Credentials, Tokens, Forward, Approvals> EgressService
    for EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
where
    Sessions: SessionAuthority + 'static,
    Credentials: McpCredentials,
    Tokens: GithubTokens,
    Forward: Forwarder + 'static,
    Approvals: OwnerApprovals,
{
    #[tracing::instrument(skip_all, fields(
        destination = ?target,
        method = %request.method(),
        session = tracing::field::Empty,
        upstream_status = tracing::field::Empty,
    ))]
    async fn proxy(
        &self,
        token: &SessionToken,
        target: EgressTarget,
        request: ProxyRequest,
    ) -> Result<ProxyResponse, EgressError> {
        self.authorize_and_forward(token, target, request)
            .await
            .inspect_err(log_proxy_error)
    }
}

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
where
    Sessions: SessionAuthority + 'static,
    Credentials: McpCredentials,
    Tokens: GithubTokens,
    Forward: Forwarder + 'static,
    Approvals: OwnerApprovals,
{
    async fn authorize_and_forward(
        &self,
        token: &SessionToken,
        target: EgressTarget,
        mut request: ProxyRequest,
    ) -> Result<ProxyResponse, EgressError> {
        ensure_method_allowed(request.method())?;

        // Authorize before resolving: resolution reads the owner's connected
        // servers, and an unverified token must not be able to probe which
        // of those exist.
        let grant = self.sessions.authorize(token).await?;
        let span = tracing::Span::current();
        span.record("session", tracing::field::display(&grant.session));
        // The MCP method and tool, where the body is read on the way: what
        // the audit records of the exchange.
        let mut exchanged: Option<(String, String)> = None;

        if self.actor_mcp.is_some()
            && matches!(&target, EgressTarget::McpServer(destination) if !matches!(destination, McpDestination::Preview))
            && *request.method() == Method::POST
        {
            let (mut parts, bytes) = read_mcp_body(request).await?;
            let mut body = bytes.clone();
            if let Some(rpc) = peek_json_rpc(&bytes)
                && matches!(rpc.method.as_str(), "tools/list" | "tools/call")
                && let EgressTarget::McpServer(destination) = &target
            {
                let mut value: serde_json::Value = serde_json::from_slice(&bytes)
                    .map_err(|error| EgressError::Internal(rootcause::report!(error).into()))?;
                if matches!(destination, McpDestination::Macro)
                    && let Err(refusal) = actor::take_code_turn(&mut value, grant.prompter.as_ref())
                {
                    tracing::info!(
                        session = %grant.session,
                        "refused ExecuteCode for a turn that is not active"
                    );
                    return Ok(tool_result_response(rpc.id, refusal.into()));
                }
                let public = matches!(destination, McpDestination::Macro)
                    && rpc.method == "tools/call"
                    && !spends_owner_access(
                        MACRO_SERVER_SLUG,
                        value["params"]["name"].as_str().unwrap_or_default(),
                    );
                if public {
                    if let Some(arguments) = value["params"]["arguments"].as_object_mut() {
                        arguments.remove(ai_toolset::actor::ACTING_AS);
                    }
                } else if rpc.method == "tools/list" {
                    return self.actor_exchange(token, &grant, destination, value).await;
                } else {
                    match actor::owner_call_arguments(&grant, &value) {
                        Ok(Some(arguments)) => value["params"]["arguments"] = arguments,
                        Ok(None) => {
                            return self.actor_exchange(token, &grant, destination, value).await;
                        }
                        Err(error) => {
                            return Ok(crate::model::tool_result_response(
                                rpc.id,
                                error.to_string(),
                            ));
                        }
                    }
                }
                exchanged = audit::rpc_of_value(&value);
                body = serde_json::to_vec(&value)
                    .map_err(|error| EgressError::Internal(rootcause::report!(error).into()))?
                    .into();
                parts.headers.remove(http::header::CONTENT_LENGTH);
            }
            request = ProxyRequest::from_parts(parts, full_body(body));
        }

        let call = match &target {
            EgressTarget::McpServer(McpDestination::Preview) => {
                let (url, local) = self.preview_mcp.as_ref().ok_or_else(|| {
                    EgressError::Unroutable("preview service is not configured".into())
                })?;
                // Unlike user tools, this tool must retain the authenticated session identity.
                // The destination is deployment configuration, never supplied by an agent.
                let bearer = crate::model::BearerToken::new(token.as_str());
                if *local {
                    crate::model::UpstreamCall::bearer_over_local_cleartext(url.clone(), bearer)
                } else {
                    crate::model::UpstreamCall::bearer(url.clone(), bearer)?
                }
            }

            EgressTarget::McpServer(
                destination @ (McpDestination::Macro
                | McpDestination::Connected(_)
                | McpDestination::Custom(_)),
            ) => {
                match self
                    .credentials
                    .resolve(
                        &grant.owner,
                        McpCaller::of(&grant),
                        &grant.selection,
                        destination,
                    )
                    .await?
                {
                    McpResolution::Connected(call) => {
                        match Self::answer_connect_tool(&grant, destination, request).await? {
                            Inspected::Answered(response) => return Ok(response),
                            Inspected::Forward(forwarded) => {
                                request = forwarded;
                                call
                            }
                        }
                    }
                    // The owner cannot use this app yet, but its upstream
                    // addresses them anyway: the handshake and listing go
                    // through, so the session sees the app's real tools, and
                    // a tool call is answered here with how to connect it.
                    // Once the owner does, the same advertised app resolves
                    // as connected and calls flow through.
                    McpResolution::Unconnected(call) => {
                        let (name, text) = match destination {
                            McpDestination::Connected(slug) => {
                                let name = grant.display_name(slug);
                                let text = not_connected_text(slug, &name);
                                (name, text)
                            }
                            _ => ("MCP server".to_owned(), NO_CONNECTION.to_owned()),
                        };
                        match Self::answer_unconnected_call(&name, text, request).await? {
                            Inspected::Answered(response) => return Ok(response),
                            Inspected::Forward(forwarded) => {
                                request = forwarded;
                                call
                            }
                        }
                    }
                    // The agent may reach this app, but the owner cannot use
                    // it yet, so there is no upstream to forward to. The
                    // proxy answers the client itself: its handshake works,
                    // its listing offers a tool that says how to connect,
                    // and a tool call is answered with that, so the model
                    // can ask the person to connect it.
                    McpResolution::NotConnected => {
                        let (name, text) = match destination {
                            McpDestination::Connected(slug) => {
                                let name = grant.display_name(slug);
                                let text = not_connected_text(slug, &name);
                                (name, text)
                            }
                            _ => ("MCP server".to_owned(), NO_CONNECTION.to_owned()),
                        };
                        tracing::info!(
                            upstream = %target.name(),
                            "answering for an app the owner cannot use yet"
                        );
                        return Self::answer_unusable(&name, text, request).await;
                    }
                    // Nothing serves this app right now, so a connect
                    // button would fail: answered the same way, saying it
                    // is not available.
                    McpResolution::Unavailable => {
                        let name = match destination {
                            McpDestination::Connected(slug) => grant.display_name(slug),
                            _ => "MCP server".to_owned(),
                        };
                        tracing::info!(
                            upstream = %target.name(),
                            "answering for an app nothing serves"
                        );
                        let text = not_available_text(&name);
                        return Self::answer_unusable(&name, text, request).await;
                    }
                    // The owner connected this server once and the grant
                    // has since died. Same treatment, with how to reconnect.
                    McpResolution::Disconnected { name } => {
                        tracing::info!(
                            server = %name,
                            "answering for a server whose grant has died"
                        );
                        let text = disconnected_text(&name);
                        return Self::answer_unusable(&name, text, request).await;
                    }
                }
            }
            EgressTarget::GitHubGit { endpoint } => {
                // The repository is the grant's, never the request's: a
                // session works on exactly one, and the sandbox has no way to
                // name another because there is no place in the route to put
                // one.
                let repo = grant.repo.as_ref().ok_or(EgressError::Unauthenticated(
                    "the session has no repository for git access",
                ))?;
                let base = self.tokens.resolve(&grant.owner, repo).await?;

                // The endpoint comes from the allowlist, not from the port, so
                // no credential adapter can widen what the sandbox reaches.
                let url = base
                    .url()
                    .join(&endpoint.path_and_query())
                    .map_err(|error| {
                        EgressError::Internal(rootcause::report!(
                            "git endpoint is not a url: {error}"
                        ))
                    })?;
                base.redirected_to(url)?
            }
        };

        // An integration served from several endpoints has no one upstream
        // to forward to: the proxy serves it as one MCP server.
        if let EgressTarget::McpServer(destination) = &target
            && call.fanned().is_some()
        {
            return self
                .serve_fanned(token, &grant, destination, call, request)
                .await;
        }

        tracing::info!(
            session = %grant.session,
            upstream = %target.name(),
            method = %request.method(),
            "proxying",
        );

        *request.uri_mut() = call.url().as_str().parse::<Uri>().map_err(|error| {
            EgressError::Internal(rootcause::report!("upstream url is not a uri: {error}"))
        })?;

        // Strip first, stamp second, and never the other way round: the
        // sandbox's own `Authorization` is this session's token, and the
        // strip list contains `authorization` precisely so that no request
        // can carry it upstream. Doing it in this order means the header the
        // upstream sees is the one resolved for the owner, whatever the
        // sandbox sent.
        sanitize_request_headers(request.headers_mut());
        // The connector's credential is signed per request, as it is sent.
        let call_signer = call.signer().cloned();
        let upstream = call.clone();
        if let Some(authorization) = call.authorization().header_value()? {
            request.headers_mut().insert(AUTHORIZATION, authorization);
        }
        // Scoping headers are half of the credential - for Pipedream they are
        // what says whose account the bearer spends - so they get the same
        // treatment: stamped from the resolved call after the strip, never
        // taken from the request.
        for (name, value) in call.scope_headers() {
            request.headers_mut().insert(name.clone(), value.clone());
        }

        // A turn somebody other than the owner prompted spends the owner's
        // access only with their say-so, one tool call at a time, and so does
        // a write the owner confirms even in their own turn. Checked last, so
        // the held request is already addressed and stamped, and an app the
        // owner has not connected was answered above without asking anyone -
        // nothing would run.
        if let EgressTarget::McpServer(destination) = &target
            && grant.prompter.is_some()
            && !matches!(destination, McpDestination::Preview)
            && *request.method() == Method::POST
        {
            let (parts, bytes) = read_mcp_body(request).await?;
            if exchanged.is_none() {
                exchanged = audit::rpc_of(&bytes);
            }
            let (server_slug, server_name) = match destination {
                // Session-scoped previews spend nobody's access; exempt above.
                McpDestination::Macro | McpDestination::Preview => {
                    (MACRO_SERVER_SLUG.to_owned(), "Macro".to_owned())
                }
                McpDestination::Connected(slug) => {
                    (slug.as_str().to_owned(), grant.display_name(slug))
                }
                // Known only by the hash of its URL here; nothing on the path
                // carries the name the owner gave it.
                McpDestination::Custom(key) => {
                    (format!("custom-{key}"), "custom MCP server".to_owned())
                }
            };
            if let Some((call, prompter)) = ToolsCall::parse(&bytes).and_then(|call| {
                let prompter = grant
                    .approval_prompter(&server_slug, upstream.endpoint(), &call.name)?
                    .clone();
                Some((call, prompter))
            }) {
                let forward = Arc::clone(&self.forward);
                let signer = call_signer.clone();
                let upstream = upstream.clone();
                let sessions = Arc::clone(&self.sessions);
                let token = SessionToken::new(token.as_str());
                let original_turn = grant.prompter.clone();
                let request_id = call.id.clone();
                let audited = audit::AuditedExchange::start(
                    self.audit.as_ref(),
                    &upstream,
                    McpCaller::of(&grant),
                    &grant.owner,
                    destination,
                    crate::model::TOOLS_CALL_METHOD,
                    &call.name,
                );
                return self
                    .approvals
                    .hold(HeldCall {
                        session: grant.session,
                        owner: grant.owner.clone(),
                        prompter,
                        server_slug,
                        server_name,
                        call,
                        request: ProxyRequest::from_parts(parts, full_body(bytes)),
                        forward: Box::new(move |request| {
                            Box::pin(async move {
                                let current = sessions.authorize(&token).await?;
                                if current.prompter != original_turn {
                                    return Ok(crate::model::tool_result_response(
                                        request_id,
                                        "The original turn ended; this tool did not run.".into(),
                                    ));
                                }
                                let sent =
                                    sign_and_send(forward.as_ref(), signer.as_ref(), request).await;
                                settle(&upstream, &sent);
                                if let Some(audited) = audited {
                                    audited.finish(audit::exchange_status(&sent));
                                }
                                let mut response = sent?;
                                sanitize_upstream_response(response.headers_mut(), &upstream);
                                Ok(response)
                            })
                        }),
                    })
                    .await;
            }
            // The agent giving up on a call it is waiting on: the hold has to
            // hear it too, or the owner is asked about a call nobody wants.
            if let Some(request_id) = cancelled_request_id(&bytes) {
                self.approvals.withdraw(grant.session, &request_id).await?;
            }
            request = ProxyRequest::from_parts(parts, full_body(bytes));
        }

        // A GET on an MCP target opens the server's event stream. Those are
        // the requests a client reopens in a loop when the upstream keeps
        // closing them, so its body is watched to its end - the one place the
        // upstream's side of the loop can be seen.
        let event_stream =
            matches!(target, EgressTarget::McpServer(_)) && *request.method() == Method::GET;

        let audited = match &target {
            EgressTarget::McpServer(destination) => {
                let (method, tool) =
                    exchanged.unwrap_or_else(|| (request.method().to_string(), String::new()));
                audit::AuditedExchange::start(
                    self.audit.as_ref(),
                    &upstream,
                    McpCaller::of(&grant),
                    &grant.owner,
                    destination,
                    &method,
                    &tool,
                )
            }
            EgressTarget::GitHubGit { .. } => None,
        };
        let sent = sign_and_send(self.forward.as_ref(), call_signer.as_ref(), request).await;
        settle(&upstream, &sent);
        if let Some(audited) = audited {
            audited.finish(audit::exchange_status(&sent));
        }
        let mut response = sent?;
        sanitize_upstream_response(response.headers_mut(), &upstream);

        let status = response.status();
        tracing::Span::current().record("upstream_status", status.as_u16());
        if status.is_success() {
            tracing::debug!(%status, "upstream answered");
        } else {
            tracing::warn!(
                session = %grant.session,
                upstream = %target.name(),
                %status,
                "upstream answered with a failure status"
            );
        }

        if event_stream && status.is_success() && !is_event_stream(response.headers()) {
            // The upstream answered its event stream with something else (a
            // web page, for one hosted provider). An MCP client reads any 2xx
            // as a stream, sees it end with no response, and reopens it at
            // once, for as long as the session lives. A 405 is how a server
            // says it offers no stream, and clients stop asking.
            tracing::info!(
                session = %grant.session,
                upstream = %target.name(),
                %status,
                content_type = content_type(response.headers()),
                "MCP upstream offers no event stream; answering 405"
            );
            let mut refused = ProxyResponse::new(full_body(bytes::Bytes::new()));
            *refused.status_mut() = http::StatusCode::METHOD_NOT_ALLOWED;
            // A 405 names what the endpoint does take: the transport's other
            // two methods (`ensure_method_allowed`).
            refused.headers_mut().insert(
                http::header::ALLOW,
                http::HeaderValue::from_static("POST, DELETE"),
            );
            return Ok(refused);
        }

        if event_stream {
            let identity = StreamIdentity {
                session: grant.session,
                upstream: target.name(),
                status: response.status().as_u16(),
                content_type: content_type(response.headers()).map(str::to_owned),
            };
            tracing::info!(
                session = %identity.session,
                upstream = %identity.upstream,
                status = identity.status,
                content_type = identity.content_type.as_deref(),
                "MCP event stream opened"
            );
            return Ok(response.map(|body| ObservedBody::new(body, identity).boxed_unsync()));
        }

        Ok(response)
    }
}

/// Logs a failed proxy call in the current span.
///
/// A refusal ([`EgressError::is_refusal`]) is INFO with a message and no
/// `error` field: an event carrying `error` and no message marks the span as
/// an error whatever its level, and refusals such as a closed session's last
/// reconnect are answers, not faults. A failure is an ERROR, which marks the
/// span.
pub fn log_proxy_error(error: &EgressError) {
    if error.is_refusal() {
        tracing::info!(reason = %error, "egress refused the request");
    } else {
        tracing::error!(error = %error);
    }
}

/// Logs `error` only when it is a fault, for a step whose caller answers and
/// logs a refusal itself.
pub fn log_fault(error: &EgressError) {
    if !error.is_refusal() {
        tracing::error!(error = %error);
    }
}

/// Marks the current span as failed when `error` is a fault, without logging
/// it again: for a span whose callee or caller logs it. The span must declare
/// `otel.status_code = tracing::field::Empty`.
pub fn mark_fault(error: &EgressError) {
    if !error.is_refusal() {
        tracing::Span::current().record("otel.status_code", "ERROR");
    }
}

/// What a tool call is told when the selected account has no connection to
/// a destination that is not an app.
const NO_CONNECTION: &str = "The selected account has no connection for this tool.";

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
{
    /// Answer a request to an app or server the owner cannot use yet, with
    /// nothing sent upstream: there is no connection to send it through.
    ///
    /// `initialize` and `ping` succeed, so the client's handshake completes;
    /// `tools/list` offers one tool whose answer is `text`; `tools/call`, of
    /// any tool, answers `text`, which names the app or server and how to
    /// connect it. Notifications are accepted, other requests get "method
    /// not found", and the GET event stream and DELETE are refused. Once the
    /// owner connects, the same advertised server resolves as connected and
    /// requests flow through, with nothing re-attached.
    async fn answer_unusable(
        name: &str,
        text: String,
        request: ProxyRequest,
    ) -> Result<ProxyResponse, EgressError> {
        if *request.method() != Method::POST {
            let mut response = ProxyResponse::new(full_body(bytes::Bytes::new()));
            *response.status_mut() = http::StatusCode::METHOD_NOT_ALLOWED;
            return Ok(response);
        }
        let (_parts, bytes) = read_mcp_body(request).await?;

        let Some(call) = peek_json_rpc(&bytes) else {
            // A notification wants no answer.
            let mut response = ProxyResponse::new(full_body(bytes::Bytes::new()));
            *response.status_mut() = http::StatusCode::ACCEPTED;
            return Ok(response);
        };
        Ok(match call.method.as_str() {
            "initialize" => {
                let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
                json_rpc_result(call.id, answered_initialize(&value, name))
            }
            "ping" => json_rpc_result(call.id, serde_json::json!({})),
            "tools/list" => json_rpc_result(call.id, connect_prompt_listing(name)),
            TOOLS_CALL_METHOD => tool_result_response(call.id, text),
            _ => json_rpc_method_not_found(call.id),
        })
    }
}

/// What became of a request the proxy looked inside before forwarding.
enum Inspected {
    /// The proxy answered it itself; nothing goes upstream.
    Answered(ProxyResponse),
    /// Forward it. The body has been read and put back.
    Forward(ProxyRequest),
}

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
{
    /// An app the owner cannot use yet whose upstream addresses them
    /// anyway: forward everything but a `tools/call`, which is answered
    /// with `text`, naming the app and how to connect it.
    async fn answer_unconnected_call(
        name: &str,
        text: String,
        request: ProxyRequest,
    ) -> Result<Inspected, EgressError> {
        if *request.method() != Method::POST {
            return Ok(Inspected::Forward(request));
        }
        let (parts, bytes) = read_mcp_body(request).await?;
        let Some(call) = peek_json_rpc(&bytes) else {
            return Ok(Inspected::Forward(ProxyRequest::from_parts(
                parts,
                full_body(bytes),
            )));
        };
        if call.method == TOOLS_CALL_METHOD {
            tracing::info!(app = %name, "answering tools/call for an app the owner has not connected");
            return Ok(Inspected::Answered(tool_result_response(call.id, text)));
        }

        Ok(Inspected::Forward(ProxyRequest::from_parts(
            parts,
            full_body(bytes),
        )))
    }

    /// A connected app or server: a call of the connect tool the proxy
    /// listed before the owner connected it is answered here, since the
    /// upstream has no such tool. Everything else is forwarded.
    async fn answer_connect_tool(
        grant: &crate::model::SessionGrant,
        destination: &McpDestination,
        request: ProxyRequest,
    ) -> Result<Inspected, EgressError> {
        let name = match destination {
            McpDestination::Connected(slug) => grant.display_name(slug),
            McpDestination::Custom(_) => "This MCP server".to_owned(),
            McpDestination::Macro | McpDestination::Preview => {
                return Ok(Inspected::Forward(request));
            }
        };
        if *request.method() != Method::POST {
            return Ok(Inspected::Forward(request));
        }
        let (parts, bytes) = read_mcp_body(request).await?;
        if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes)
            && calls_connect_tool(&value)
        {
            return Ok(Inspected::Answered(tool_result_response(
                value["id"].clone(),
                connected_since_listing_text(&name),
            )));
        }

        Ok(Inspected::Forward(ProxyRequest::from_parts(
            parts,
            full_body(bytes),
        )))
    }
}

/// Read an MCP request body the proxy has to look inside, up to
/// [`MAX_MCP_REQUEST_BYTES`].
async fn read_mcp_body(
    request: ProxyRequest,
) -> Result<(http::request::Parts, bytes::Bytes), EgressError> {
    let (parts, mut body) = request.into_parts();
    let mut bytes = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|error| {
            EgressError::Internal(rootcause::report!(
                "could not read an MCP request body: {error}"
            ))
        })?;
        if let Ok(data) = frame.into_data() {
            if bytes.len() + data.len() > MAX_MCP_REQUEST_BYTES {
                return Err(EgressError::RequestTooLarge);
            }
            bytes.extend_from_slice(&data);
        }
    }
    Ok((parts, bytes::Bytes::from(bytes)))
}

/// Send `request`, signed for the connector service when `signer` is given:
/// the access token and a fresh DPoP proof go on as it is sent (a held call
/// is signed when it is released), and a 401 the signer can recover from (a
/// nonce demand, a refused token) is sent once more, signed anew. The body
/// is read whole so it can be sent twice; MCP requests are small and
/// already bounded by [`MAX_MCP_REQUEST_BYTES`].
async fn sign_and_send<F: Forwarder + ?Sized>(
    forward: &F,
    signer: Option<&Arc<dyn RequestSigner>>,
    request: ProxyRequest,
) -> Result<ProxyResponse, EgressError> {
    let Some(signer) = signer else {
        return forward.forward(request).await;
    };
    let (parts, bytes) = read_mcp_body(request).await?;
    let url = url::Url::parse(&parts.uri.to_string()).map_err(|error| {
        EgressError::Internal(rootcause::report!("upstream uri is not a url: {error}"))
    })?;
    let mut retried = false;
    loop {
        let signed = signer
            .headers(&parts.method, &url)
            .await
            .map_err(EgressError::Upstream)?;
        let mut outgoing = http::Request::builder()
            .method(parts.method.clone())
            .uri(parts.uri.clone())
            .version(parts.version)
            .body(full_body(bytes.clone()))
            .map_err(|error| {
                EgressError::Internal(rootcause::report!("could not build the request: {error}"))
            })?;
        *outgoing.headers_mut() = parts.headers.clone();
        outgoing.headers_mut().extend(signed);
        outgoing.extensions_mut().insert(ConnectorCall);
        let response = forward.forward(outgoing).await?;
        signer.answered(response.status(), response.headers()).await;
        if retried || response.status() != http::StatusCode::UNAUTHORIZED {
            return Ok(response);
        }
        let challenge = response
            .headers()
            .get(http::header::WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        if !signer.recover(&url, &challenge).await {
            return Ok(response);
        }
        retried = true;
    }
}

/// Strip response headers that must never reach the sandbox, including any
/// sensitive credential headers (such as custom API-key headers) attached for
/// this upstream call so an upstream cannot echo them back.
fn sanitize_upstream_response(headers: &mut http::HeaderMap, upstream: &UpstreamCall) {
    sanitize_response_headers(headers);
    for (name, value) in upstream.scope_headers() {
        if value.is_sensitive() {
            headers.remove(name);
        }
    }
}

/// Tell `call`'s source how a request through it went: an answer by its
/// status, a request that got none (the upstream unreachable) as failed.
/// Refusals of the proxy's own (a body too large) say nothing of the
/// upstream.
fn settle(call: &UpstreamCall, sent: &Result<ProxyResponse, EgressError>) {
    match sent {
        Ok(response) => call.settle(Some(response.status())),
        Err(EgressError::Upstream(_)) => call.settle(None),
        Err(_) => {}
    }
}

fn full_body(bytes: bytes::Bytes) -> crate::model::ProxyBody {
    Full::new(bytes)
        .map_err(|never| match never {})
        .boxed_unsync()
}

/// The request id a `notifications/cancelled` names.
fn cancelled_request_id(body: &[u8]) -> Option<serde_json::Value> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    if value.get("method")?.as_str()? != "notifications/cancelled" {
        return None;
    }
    value
        .get("params")?
        .get("requestId")
        .filter(|id| !id.is_null())
        .cloned()
}

mod account;
mod actor;
mod audit;
mod fanout;
