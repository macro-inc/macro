//! Resolve each call's explicit actor before credentials or approvals.

use super::*;
use crate::domain::approval::{InProcessCall, refusal};
use crate::domain::model::{
    AgentSessionId, McpCaller, RoutineAppGrant, SessionGrant, calls_connect_tool,
    connect_prompt_listing, connected_since_listing_text, disconnected_text, not_connected_text,
    out_of_scope_text, tool_error_result, tool_result_response,
};
use agent_session::domain::model::TurnPrompter;
use ai_toolset::actor::{ToolActor, add_actor_schema};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use tracing::Instrument as _;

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
    #[tracing::instrument(skip_all, err, fields(session_id = %grant.session, ?destination))]
    pub(super) async fn actor_exchange(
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
            .resolve_upstream(&Reaching::session(grant, user), destination, listing)
            .await?
        {
            Reach::Upstream(_) if calls_connect_tool(&request) => {
                return Ok(tool_result_response(
                    id,
                    connected_since_listing_text(&connect_tool_owner(grant, destination)),
                ));
            }
            Reach::Upstream(upstream) => upstream,
            Reach::Listed(result) => return listing_response(id, result, destination),
            Reach::Refused(text) => return Ok(tool_result_response(id, text)),
        };
        let transport = self
            .actor_mcp
            .clone()
            .ok_or(EgressError::Unauthenticated("actor transport unavailable"))?;
        let session_id = grant.session;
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
        exchange_result(
            transport.as_ref(),
            McpCaller::Session(session_id),
            acting_user,
            upstream,
            destination,
            request,
            listing,
        )
        .await
    }

    /// The upstream `reaching`'s account reaches `destination` through, or
    /// what to answer in its place.
    async fn resolve_upstream(
        &self,
        reaching: &Reaching<'_>,
        destination: &McpDestination,
        listing: bool,
    ) -> Result<Reach, EgressError> {
        let name = || match destination {
            McpDestination::Connected(slug) => reaching.name(slug),
            _ => "this MCP server".to_owned(),
        };
        let resolution = match self
            .credentials
            .resolve(
                reaching.user,
                reaching.agent,
                reaching.key,
                reaching.selection,
                destination,
            )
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
            McpResolution::Connected(call) => Reach::Upstream(call),
            // Lists the app's real tools; a call waits for a connection.
            McpResolution::Unconnected(call) if listing => Reach::Upstream(call),
            McpResolution::NotConnected if listing => {
                Reach::Listed(connect_prompt_listing(&name()))
            }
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

/// Who an exchange spends and what they may reach: a session's selection,
/// or the apps a routine declares.
pub(super) struct Reaching<'a> {
    /// The account the exchange spends.
    user: &'a MacroUserIdStr<'static>,
    /// The agent Macro's own tools write as; connected apps ignore it.
    agent: bot_id::BotId,
    /// The session or run the credential is resolved for.
    key: uuid::Uuid,
    /// What may be reached.
    selection: &'a connectors::Selection,
    /// The session, whose agent's names for its apps a person knows.
    grant: Option<&'a SessionGrant>,
}

impl<'a> Reaching<'a> {
    /// `user` reaching what `grant`'s session was given.
    pub(super) fn session(grant: &'a SessionGrant, user: &'a MacroUserIdStr<'static>) -> Self {
        Self {
            user,
            agent: grant.agent,
            key: grant.session.as_uuid(),
            selection: &grant.selection,
            grant: Some(grant),
        }
    }

    /// What a person calls `slug`.
    fn name(&self, slug: &crate::domain::model::McpServerSlug) -> String {
        match self.grant {
            Some(grant) => grant.display_name(slug),
            None => crate::domain::model::readable_slug(slug),
        }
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
    Upstream(UpstreamCall),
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
            .resolve_upstream(&Reaching::session(grant, user), destination, listing)
            .await?
        {
            Reach::Upstream(_) if calls_connect_tool(&request) => {
                return Ok(tool_error_result(connected_since_listing_text(
                    &connect_tool_owner(grant, destination),
                )));
            }
            Reach::Upstream(upstream) => upstream,
            Reach::Listed(result) => return Ok(result),
            Reach::Refused(text) => return Ok(tool_error_result(text)),
        };
        if !listing
            && let Some(text) = self
                .hold_owner_call(grant, user, destination, &request)
                .await?
        {
            return Ok(tool_error_result(text));
        }
        let transport = self
            .actor_mcp
            .clone()
            .ok_or(EgressError::Unauthenticated("actor transport unavailable"))?;
        match traced_exchange(
            transport.as_ref(),
            McpCaller::Session(grant.session),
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

impl<Sessions, Credentials, Tokens, Forward, Approvals> RoutineMcpExchange
    for EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
where
    Sessions: SessionAuthority,
    Credentials: McpCredentials,
    Tokens: GithubTokens,
    Forward: Forwarder + 'static,
    Approvals: OwnerApprovals,
{
    /// The rules a routine's Ask AI step works under, applied to its code
    /// step: its prompter is the owner's own program, so nothing waits for
    /// the owner except a write they confirm in their own turn too
    /// ([`owner_confirms`](crate::domain::approval::owner_confirms)). A code
    /// step has no session to hold that call in, so it is refused, never run
    /// unconfirmed. Only the apps the routine declares are reached, through
    /// the same credential resolution and not-connected answers.
    #[tracing::instrument(skip_all, err, fields(routine.run_id = %grant.run, app.key = %app))]
    async fn routine_exchange(
        &self,
        grant: &RoutineAppGrant,
        app: &crate::domain::model::McpServerSlug,
        request: Value,
    ) -> Result<Value, EgressError> {
        let destination = McpDestination::Connected(app.clone());
        let listing = request["method"] == "tools/list";
        let selection = connectors::Selection::Apps(grant.apps.clone());
        let reaching = Reaching {
            user: &grant.owner,
            agent: grant.agent,
            key: grant.run,
            selection: &selection,
            grant: None,
        };
        let upstream = match self
            .resolve_upstream(&reaching, &destination, listing)
            .await?
        {
            Reach::Upstream(_) if calls_connect_tool(&request) => {
                return Ok(tool_error_result(connected_since_listing_text(
                    &reaching.name(app),
                )));
            }
            Reach::Upstream(upstream) => upstream,
            Reach::Listed(result) => return Ok(result),
            Reach::Refused(text) => return Ok(tool_error_result(text)),
        };
        let tool = request["params"]["name"].as_str().unwrap_or_default();
        if !listing && crate::domain::approval::owner_confirms(app.as_str(), tool) {
            return Ok(tool_error_result(format!(
                "{} asks its owner to confirm every change {tool} makes, and a routine's code step has nobody to ask. This call did not run: make this change from the routine's Ask AI step instead.",
                reaching.name(app)
            )));
        }
        let transport = self
            .actor_mcp
            .clone()
            .ok_or(EgressError::Unauthenticated("actor transport unavailable"))?;
        match traced_exchange(
            transport.as_ref(),
            McpCaller::RoutineRun(grant.run),
            grant.owner.clone(),
            upstream,
            &destination,
            request,
        )
        .await
        {
            Ok(result) => Ok(result),
            // Refused before it ran: the caller paces and retries it.
            Err(error @ EgressError::RateLimited { .. }) => Err(error),
            Err(error) if !listing => {
                tracing::warn!(?error, "routine MCP exchange failed");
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
        let Some(prompter) = grant.approval_prompter(&server_slug, &tool) else {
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
const RATE_LIMITED: &str = "The app is rate limiting the selected account; this call did not run. Make fewer calls and try again later.";

/// One MCP exchange with an upstream server, as an outbound span: where it
/// went, how big it was and how it ended. Never its arguments or result.
async fn traced_exchange(
    transport: &dyn crate::domain::ports::ActorMcpTransport,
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
    let (session, run) = match caller {
        McpCaller::Session(session) => (Some(session.to_string()), None),
        McpCaller::RoutineRun(run) => (None, Some(run.to_string())),
    };
    let span = tracing::info_span!(
        "connected_app.mcp_exchange",
        otel.kind = "client",
        otel.status_code = tracing::field::Empty,
        agent_session_id = session,
        routine.run_id = run,
        server.address = upstream.url().host_str().unwrap_or_default(),
        app.kind = app_kind,
        app.key = app_key,
        mcp.method = request["method"].as_str().unwrap_or_default(),
        mcp.request_bytes = tracing::field::Empty,
        mcp.response_bytes = tracing::field::Empty,
        mcp.outcome = tracing::field::Empty,
    );
    // Sizing serializes the JSON again; skip it when nobody records the span.
    let traced = !span.is_disabled();
    if traced {
        span.record("mcp.request_bytes", json_bytes(&request));
    }
    let result = transport
        .exchange(caller, actor, upstream, request)
        .instrument(span.clone())
        .await;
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
const UNKNOWN_OUTCOME: &str = "The selected account's tool could not complete. Its outcome may be unknown; check state before retrying writes.";

async fn exchange_result(
    transport: &dyn crate::domain::ports::ActorMcpTransport,
    caller: McpCaller,
    actor: macro_user_id::user_id::MacroUserIdStr<'static>,
    upstream: UpstreamCall,
    destination: &McpDestination,
    request: Value,
    listing: bool,
) -> Result<ProxyResponse, EgressError> {
    let id = request["id"].clone();
    let result =
        match traced_exchange(transport, caller, actor, upstream, destination, request).await {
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

/// A `tools/list` answer as the sandbox sees it: tools that already choose
/// an account are left out, and every tool that spends one takes
/// `acting_as`.
fn listing_response(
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

fn json_response(body: &Value) -> Result<ProxyResponse, EgressError> {
    let body = serde_json::to_vec(body)
        .map_err(|error| EgressError::Internal(rootcause::report!(error).into()))?;
    let mut response = ProxyResponse::new(full_body(body.into()));
    response.headers_mut().insert(
        http::header::CONTENT_TYPE,
        http::HeaderValue::from_static("application/json"),
    );
    Ok(response)
}
