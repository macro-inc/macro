//! Resolve each call's explicit actor before credentials or approvals.

use super::*;
use crate::approval::{InProcessCall, refusal};
use crate::model::{
    AgentSessionId, McpCaller, SessionGrant, calls_connect_tool, connect_prompt_listing,
    connected_since_listing_text, disconnected_text, not_available_text, not_connected_text,
    out_of_scope_text, tool_error_result, tool_result_response,
};
use agent_session_core::model::TurnPrompter;
use ai_toolset::actor::{ToolActor, add_actor_schema};
use integrations_core::models::Selection;
use integrations_core::served::CallStatus;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use tracing::Instrument as _;

/// The tool every prompt tells the model to name its turn for.
const EXECUTE_CODE: &str = "ExecuteCode";
/// The argument that names it.
const TURN_ID: &str = "turn_id";
/// The answer to a call for a turn that is not the current one, worded as
/// the in-process runtime words it.
pub(super) const STALE_TURN: &str =
    "The original execution turn is no longer active; nothing was done.";

/// Checks and drops the `turn_id` of a call to Macro's own `ExecuteCode`.
///
/// Every prompt tells the model to send its turn as `turn_id` with
/// `ExecuteCode`. The session server's `ExecuteCode` requires it, but
/// Macro's own takes no `turn_id` and refuses unknown fields, so a model
/// that picked it was refused. A `turn_id` other than the turn the session
/// had last dispatched when egress authorized the request, or one sent
/// before any turn, is refused here, so a stale call never runs; the
/// current one is dropped, so the call runs on whichever server the model
/// picked. The turn is compared as a UUID, as the session server parses
/// it. A call without `turn_id` is left as it was. Unlike the session
/// server, this neither requires the turn to be still running nor stops
/// the program when the turn ends: Macro's own `ExecuteCode` never checked
/// turns.
pub(super) fn take_code_turn(
    request: &mut Value,
    prompter: Option<&TurnPrompter>,
) -> Result<(), &'static str> {
    if request["method"] != TOOLS_CALL_METHOD || request["params"]["name"] != EXECUTE_CODE {
        return Ok(());
    }
    let Some(turn) = request
        .pointer_mut("/params/arguments")
        .and_then(Value::as_object_mut)
        .and_then(|arguments| arguments.remove(TURN_ID))
    else {
        return Ok(());
    };
    let turn = turn
        .as_str()
        .and_then(|turn| macro_uuid::Uuid::parse_str(turn).ok());
    match (turn, prompter) {
        (Some(turn), Some(prompter)) if turn == prompter.action_id.as_uuid() => Ok(()),
        _ => Err(STALE_TURN),
    }
}

/// Preserve the original MCP session/callback capabilities for owner calls.
/// Other-account calls use independently authenticated, actor-keyed sessions.
pub(super) fn owner_call_arguments(
    grant: &SessionGrant,
    request: &Value,
) -> Result<Option<Value>, ai_toolset::actor::ActorError> {
    let prompter = grant
        .prompter
        .as_ref()
        .ok_or(ai_toolset::actor::ActorError::NoActiveTurn)?;
    let (actor, arguments) = ToolActor::take(&request["params"]["arguments"])?;
    let user = actor.resolve(&grant.owner, prompter.acting_user())?;
    Ok((user == &grant.owner).then_some(arguments))
}

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
where
    Sessions: SessionAuthority,
    Credentials: McpCredentials,
    Tokens: GithubTokens,
    Forward: Forwarder + 'static,
    Approvals: OwnerApprovals,
{
    // No `err`: a refusal (a server the owner removed, a closed session) is
    // answered and logged by the proxy, so this span is marked only for a
    // fault.
    #[tracing::instrument(skip_all, fields(
        session_id = %grant.session,
        ?destination,
        otel.status_code = tracing::field::Empty,
    ))]
    pub(super) async fn actor_exchange(
        &self,
        token: &SessionToken,
        grant: &SessionGrant,
        destination: &McpDestination,
        request: Value,
    ) -> Result<ProxyResponse, EgressError> {
        self.exchange_for_actor(token, grant, destination, request)
            .await
            .inspect_err(mark_fault)
    }

    async fn exchange_for_actor(
        &self,
        token: &SessionToken,
        grant: &SessionGrant,
        destination: &McpDestination,
        mut request: Value,
    ) -> Result<ProxyResponse, EgressError> {
        let id = request["id"].clone();
        let listing = request["method"] == "tools/list";
        let requester = grant.prompter.as_ref().and_then(TurnPrompter::acting_user);
        let public = matches!(destination, McpDestination::Macro)
            && !listing
            && !spends_owner_access(
                MACRO_SERVER_SLUG,
                request["params"]["name"].as_str().unwrap_or_default(),
            );
        let (actor, user) = if listing || public {
            // Keep the session owner's configured catalog. Selecting requester
            // changes execution credentials, not which integrations are advertised.
            if public && let Some(arguments) = request["params"]["arguments"].as_object_mut() {
                arguments.remove(ai_toolset::actor::ACTING_AS);
            }
            (ToolActor::Owner, &grant.owner)
        } else {
            let (actor, arguments) = match ToolActor::take(&request["params"]["arguments"]) {
                Ok(selection) => selection,
                Err(error) => return Ok(tool_result_response(id, error.to_string())),
            };
            request["params"]["arguments"] = arguments;
            let user = match actor.resolve(&grant.owner, requester) {
                Ok(user) => user,
                Err(error) => return Ok(tool_result_response(id, error.to_string())),
            };
            (actor, user)
        };
        tracing::info!(session = %grant.session, ?actor, listing, "resolved MCP actor");
        let upstream = match self
            .resolve_upstream(grant, user, destination, listing)
            .await?
        {
            Reach::Upstream(_) if calls_connect_tool(&request) => {
                return Ok(tool_result_response(
                    id,
                    connected_since_listing_text(&connect_tool_owner(grant, destination)),
                ));
            }
            Reach::Upstream(upstream) => *upstream,
            Reach::Listed(result) => return listing_response(id, result, destination),
            Reach::Refused(text) => return Ok(tool_result_response(id, text)),
        };
        let transport = self
            .actor_mcp
            .clone()
            .ok_or(EgressError::Unauthenticated("actor transport unavailable"))?;
        let caller = McpCaller::of(grant);
        let acting_user = user.clone();
        if !listing {
            let current = self.sessions.authorize(token).await?;
            if current.prompter != grant.prompter {
                return Ok(tool_result_response(
                    id,
                    "The original turn ended; this tool did not run.".into(),
                ));
            }
        }
        self.exchange_result(
            transport.as_ref(),
            caller,
            acting_user,
            upstream,
            destination,
            request,
            listing,
        )
        .await
    }

    /// The upstream `user`'s connection reaches `destination` through, or
    /// what to answer in its place.
    async fn resolve_upstream(
        &self,
        grant: &SessionGrant,
        user: &MacroUserIdStr<'static>,
        destination: &McpDestination,
        listing: bool,
    ) -> Result<Reach, EgressError> {
        let name = || match destination {
            McpDestination::Connected(slug) => grant.display_name(slug),
            _ => "this MCP server".to_owned(),
        };
        self.reach(
            user,
            McpCaller::of(grant),
            &grant.selection,
            destination,
            listing,
            name,
        )
        .await
    }

    /// [`Self::resolve_upstream`] for any caller: `name` is what the answers
    /// call the app or server.
    pub(super) async fn reach(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: McpCaller,
        selection: &Selection,
        destination: &McpDestination,
        listing: bool,
        name: impl Fn() -> String,
    ) -> Result<Reach, EgressError> {
        let resolution = match self
            .credentials
            .resolve(user, caller, selection, destination)
            .await
        {
            Ok(resolution) => resolution,
            Err(EgressError::UnknownCustomServer(_)) if !listing => return Ok(Reach::Refused(
                "This custom MCP server is not connected for the selected actor. Ask them to add or reconnect that server in Agents → Connections. Do not switch accounts unless they requested it.".into())),
            Err(EgressError::OutOfScope) if !listing => {
                return Ok(Reach::Refused(out_of_scope_text(&name())));
            }
            Err(error) => return Err(error),
        };
        Ok(match resolution {
            McpResolution::Connected(call) => Reach::Upstream(Box::new(call)),
            // Lists the app's real tools; a call waits for a connection.
            McpResolution::Unconnected(call) if listing => Reach::Upstream(Box::new(call)),
            McpResolution::NotConnected | McpResolution::Unavailable if listing => {
                Reach::Listed(connect_prompt_listing(&name()))
            }
            McpResolution::Unavailable => Reach::Refused(not_available_text(&name())),
            McpResolution::Unconnected(_) | McpResolution::NotConnected => {
                Reach::Refused(match destination {
                    McpDestination::Connected(slug) => not_connected_text(slug, &name()),
                    _ => "The selected actor has no connection for this tool.".into(),
                })
            }
            McpResolution::Disconnected { name } if listing => {
                Reach::Listed(connect_prompt_listing(&name))
            }
            McpResolution::Disconnected { name } => Reach::Refused(disconnected_text(&name)),
        })
    }
}

/// The name a connect-tool answer gives the app or server it was listed for.
fn connect_tool_owner(grant: &SessionGrant, destination: &McpDestination) -> String {
    match destination {
        McpDestination::Connected(slug) => grant.display_name(slug),
        _ => "This MCP server".to_owned(),
    }
}

/// Where an actor's MCP exchange goes.
pub(super) enum Reach {
    /// The upstream the account's connection reaches.
    Upstream(Box<UpstreamCall>),
    /// No upstream: list these tools in its place.
    Listed(Value),
    /// No upstream: answer a tool call with this text.
    Refused(String),
}

impl<Sessions, Credentials, Tokens, Forward, Approvals> SessionMcpExchange
    for EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
where
    Sessions: SessionAuthority,
    Credentials: McpCredentials,
    Tokens: GithubTokens,
    Forward: Forwarder + 'static,
    Approvals: OwnerApprovals,
{
    /// The session's grant, read by id for an in-process caller that has
    /// authorized its own request against the session.
    async fn session_grant(&self, session: AgentSessionId) -> Result<SessionGrant, EgressError> {
        self.sessions.authorize_session(session).await
    }

    /// One `tools/list` or `tools/call` on a connected app or custom server as
    /// `user`, for an in-process caller that already settled which account
    /// the call spends and that it may spend it.
    ///
    /// The same credential resolution and independently authenticated
    /// transport as a sandbox's requester call, so an app the account has
    /// not connected, or whose grant died, answers with the same tool result.
    /// Returns the MCP `result` payload. Listing reads the owner's catalog,
    /// as every session's discovery does.
    #[tracing::instrument(skip_all, err, fields(session_id = %grant.session, ?destination))]
    async fn exchange_as(
        &self,
        grant: &SessionGrant,
        user: &MacroUserIdStr<'static>,
        destination: &McpDestination,
        request: Value,
    ) -> Result<Value, EgressError> {
        if !matches!(
            destination,
            McpDestination::Connected(_) | McpDestination::Custom(_)
        ) {
            return Err(EgressError::Unroutable(
                "only connected apps and custom servers are exchanged here".into(),
            ));
        }
        let listing = request["method"] == "tools/list";
        let user = if listing { &grant.owner } else { user };
        let upstream = match self
            .resolve_upstream(grant, user, destination, listing)
            .await?
        {
            Reach::Upstream(_) if calls_connect_tool(&request) => {
                return Ok(tool_error_result(connected_since_listing_text(
                    &connect_tool_owner(grant, destination),
                )));
            }
            Reach::Upstream(upstream) => *upstream,
            Reach::Listed(result) => return Ok(result),
            Reach::Refused(text) => return Ok(tool_error_result(text)),
        };
        let transport = self
            .actor_mcp
            .clone()
            .ok_or(EgressError::Unauthenticated("actor transport unavailable"))?;
        if !listing {
            // The endpoint a fanned integration's call goes to decides
            // whether the owner confirms it.
            let endpoint = match upstream.fanned() {
                Some(_) => self
                    .route(
                        transport.as_ref(),
                        McpCaller::of(grant),
                        user,
                        &upstream,
                        destination,
                        request.clone(),
                    )
                    .await?
                    .endpoint()
                    .map(str::to_owned),
                None => upstream.endpoint().map(str::to_owned),
            };
            if let Some(text) = self
                .hold_owner_call(grant, user, destination, endpoint.as_deref(), &request)
                .await?
            {
                return Ok(tool_error_result(text));
            }
        }
        match self
            .exchange_upstream(
                transport.as_ref(),
                McpCaller::of(grant),
                user.clone(),
                upstream,
                destination,
                request,
            )
            .await
        {
            Ok(result) => Ok(result),
            // Refused before it ran: the caller paces and retries it.
            Err(error @ EgressError::RateLimited { .. }) => Err(error),
            Err(error) if !listing => {
                tracing::warn!(?error, "actor MCP exchange failed");
                Ok(tool_error_result(UNKNOWN_OUTCOME.into()))
            }
            Err(error) => Err(error),
        }
    }
}

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
where
    Sessions: SessionAuthority,
    Approvals: OwnerApprovals,
{
    /// A call spending the owner's access in a turn somebody else prompted
    /// waits for the owner, one call at a time, the same as a sandbox's
    /// held call: the same approval record, announcement and standing
    /// approvals. So does a write the owner confirms, in any turn. `Some`
    /// with what to tell the model when it may not run.
    async fn hold_owner_call(
        &self,
        grant: &SessionGrant,
        user: &MacroUserIdStr<'static>,
        destination: &McpDestination,
        endpoint: Option<&str>,
        request: &Value,
    ) -> Result<Option<String>, EgressError> {
        if *user != grant.owner {
            return Ok(None);
        }
        let (server_slug, server_name) = match destination {
            McpDestination::Connected(slug) => (slug.as_str().to_owned(), grant.display_name(slug)),
            McpDestination::Custom(key) => {
                (format!("custom-{key}"), "custom MCP server".to_owned())
            }
            McpDestination::Macro | McpDestination::Preview => {
                return Err(EgressError::Unroutable(
                    "only connected apps and custom servers are exchanged here".into(),
                ));
            }
        };
        let tool = request["params"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let Some(prompter) = grant.approval_prompter(&server_slug, endpoint, &tool) else {
            return Ok(None);
        };
        let status = self
            .approvals
            .hold_in_process(InProcessCall {
                session: grant.session,
                owner: grant.owner.clone(),
                prompter: prompter.clone(),
                server_slug,
                server_name,
                tool_name: tool.clone(),
                arguments: request["params"]["arguments"].clone(),
            })
            .await?;
        let current = self.sessions.authorize_session(grant.session).await?;
        if current.prompter != grant.prompter {
            return Ok(Some(
                "The original turn ended; this tool did not run.".into(),
            ));
        }
        Ok(refusal(status, grant.owner.email_str(), &tool))
    }
}

/// What a call the upstream refused with HTTP 429 says: it did not run.
pub(super) const RATE_LIMITED: &str = "The app is rate limiting the selected account; this call did not run. Make fewer calls and try again later.";

/// One MCP exchange with an upstream server, as an outbound span: where it
/// went, how big it was and how it ended. Never its arguments or result.
pub(super) async fn traced_exchange(
    transport: &dyn crate::ports::ActorMcpTransport,
    audit: Option<&std::sync::Arc<dyn integrations_core::served::AuditSink>>,
    caller: McpCaller,
    actor: macro_user_id::user_id::MacroUserIdStr<'static>,
    upstream: UpstreamCall,
    destination: &McpDestination,
    request: Value,
) -> Result<Value, EgressError> {
    let (app_kind, app_key) = match destination {
        McpDestination::Connected(slug) => ("connected", slug.as_str()),
        McpDestination::Custom(key) => ("custom", key.as_str()),
        McpDestination::Macro => ("macro", MACRO_SERVER_SLUG),
        McpDestination::Preview => ("preview", "preview"),
    };
    let span = tracing::info_span!(
        "connected_app.mcp_exchange",
        otel.kind = "client",
        otel.status_code = tracing::field::Empty,
        agent_session_id = tracing::field::Empty,
        mcp.caller = tracing::field::Empty,
        server.address = upstream.url().host_str().unwrap_or_default(),
        app.kind = app_kind,
        app.key = app_key,
        mcp.endpoint = upstream.endpoint().unwrap_or_default(),
        mcp.method = request["method"].as_str().unwrap_or_default(),
        mcp.request_bytes = tracing::field::Empty,
        mcp.response_bytes = tracing::field::Empty,
        mcp.outcome = tracing::field::Empty,
    );
    match caller {
        McpCaller::Session { session, .. } => {
            span.record("agent_session_id", tracing::field::display(session));
            span.record("mcp.caller", "session");
        }
        McpCaller::Account => {
            span.record("mcp.caller", "account");
        }
    }
    // Sizing serializes the JSON again; skip it when nobody records the span.
    let traced = !span.is_disabled();
    if traced {
        span.record("mcp.request_bytes", json_bytes(&request));
    }
    let reported = upstream.clone();
    let (method, tool) = super::audit::rpc_of_value(&request).unwrap_or_default();
    let audited = super::audit::AuditedExchange::start(
        audit,
        &upstream,
        caller,
        &actor,
        destination,
        &method,
        &tool,
    );
    let result = transport
        .exchange(caller, actor, upstream, request)
        .instrument(span.clone())
        .await;
    // The MCP client hides the answer's status, so any upstream failure
    // tells the upstream's source; a rate limit is the upstream working.
    if let Err(EgressError::Upstream(_)) = &result {
        reported.settle(None);
    }
    match &result {
        Ok(value) => {
            if traced {
                span.record("mcp.response_bytes", json_bytes(value));
            }
            let outcome = if value["isError"] == Value::Bool(true) {
                "tool_error"
            } else {
                "ok"
            };
            span.record("mcp.outcome", outcome);
            if let Some(audited) = audited {
                audited.finish(if outcome == "ok" {
                    CallStatus::Ok
                } else {
                    CallStatus::ToolError
                });
            }
        }
        Err(error) => {
            // The limiter's own `mcp.call_budget` span, inside this one,
            // records its waits, attempts and refusals.
            let outcome = if matches!(error, EgressError::RateLimited { .. }) {
                "rate_limited"
            } else {
                "upstream_error"
            };
            span.record("mcp.outcome", outcome);
            span.record("otel.status_code", "ERROR");
            if let Some(audited) = audited {
                audited.finish(if matches!(error, EgressError::RateLimited { .. }) {
                    CallStatus::RateLimited
                } else {
                    CallStatus::Failed
                });
            }
        }
    }
    result
}

/// The length of `value` as JSON, without keeping the text.
fn json_bytes(value: &Value) -> i64 {
    struct Counter(usize);
    impl std::io::Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut counter = Counter(0);
    let _ = serde_json::to_writer(&mut counter, value);
    i64::try_from(counter.0).unwrap_or(i64::MAX)
}

/// What a failed call says: it may have run upstream before failing.
pub(super) const UNKNOWN_OUTCOME: &str = "The selected account's tool could not complete. Its outcome may be unknown; check state before retrying writes.";

impl<Sessions, Credentials, Tokens, Forward, Approvals>
    EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
{
    /// One exchange as the JSON-RPC response the sandbox reads; a call that
    /// could not run is an `isError` result saying why.
    #[expect(
        clippy::too_many_arguments,
        reason = "one exchange's parts, passed through"
    )]
    async fn exchange_result(
        &self,
        transport: &dyn crate::ports::ActorMcpTransport,
        caller: McpCaller,
        actor: macro_user_id::user_id::MacroUserIdStr<'static>,
        upstream: UpstreamCall,
        destination: &McpDestination,
        request: Value,
        listing: bool,
    ) -> Result<ProxyResponse, EgressError> {
        let id = request["id"].clone();
        let result = match self
            .exchange_upstream(transport, caller, actor, upstream, destination, request)
            .await
        {
            Ok(result) => result,
            Err(EgressError::RateLimited { .. }) if !listing => {
                return Ok(tool_result_response(id, RATE_LIMITED.into()));
            }
            Err(error) if !listing => {
                tracing::warn!(?error, "actor MCP exchange failed");
                return Ok(tool_result_response(id, UNKNOWN_OUTCOME.into()));
            }
            Err(error) => return Err(error),
        };
        if listing {
            return listing_response(id, result, destination);
        }
        json_response(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }
}

/// A `tools/list` answer as the sandbox sees it: tools that already choose
/// an account are left out, and every tool that spends one takes
/// `acting_as`.
pub(super) fn listing_response(
    id: Value,
    mut result: Value,
    destination: &McpDestination,
) -> Result<ProxyResponse, EgressError> {
    let macro_tools = matches!(destination, McpDestination::Macro);
    if let Some(tools) = result["tools"].as_array_mut() {
        tools.retain(|tool| {
            !tool["inputSchema"]["properties"]
                .as_object()
                .is_some_and(|properties| properties.contains_key(ai_toolset::actor::ACTING_AS))
        });
        for tool in tools {
            if macro_tools
                && !spends_owner_access(
                    MACRO_SERVER_SLUG,
                    tool["name"].as_str().unwrap_or_default(),
                )
            {
                continue;
            }
            if let Some(schema) = tool["inputSchema"].as_object_mut() {
                add_actor_schema(schema);
            }
        }
    }
    json_response(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

pub(super) fn json_response(body: &Value) -> Result<ProxyResponse, EgressError> {
    let body = serde_json::to_vec(body)
        .map_err(|error| EgressError::Internal(rootcause::report!(error).into()))?;
    let mut response = ProxyResponse::new(full_body(body.into()));
    response.headers_mut().insert(
        http::header::CONTENT_TYPE,
        http::HeaderValue::from_static("application/json"),
    );
    Ok(response)
}
