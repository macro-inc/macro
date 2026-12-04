//! Macro Internal MCP: session tools served by the harness, separate from workspace MCP.

use agent_code_mode::{domain::reviews::ReviewService, inbound::reviews::ReviewToolContext};
use agent_code_mode::{
    domain::{CodeModeKind, SessionCodeMode},
    inbound::toolset::CodeModeToolContext,
};
use std::sync::{Arc, OnceLock};
use tracing::Instrument as _;

use agent_session::domain::ports::AgentSessionRepo;
use agent_session::{
    domain::{pull_request::SessionPullRequests, session_task::SessionTasks},
    inbound::toolset::{LinkTask, SessionToolContext, SetPullRequest, TaskPullRequestsTool},
};
use ai_toolset::{AsyncToolCollection, RequestContext, ToolSet};
use axum::{
    Router,
    extract::Request,
    middleware::{self, Next},
    response::Response,
};
use cognition::domain::Cognition;
use rmcp::{
    ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};

mod authenticated_session;
use authenticated_session::AuthenticatedSession;

#[cfg(test)]
mod test;

fn toolset() -> AsyncToolCollection<SessionToolContext> {
    AsyncToolCollection::new()
        .add_tool::<SetPullRequest, SessionToolContext>()
        .add_tool::<LinkTask, SessionToolContext>()
        .add_tool::<TaskPullRequestsTool, SessionToolContext>()
}

/// Admit only the explicitly configured egress origins and standard gateway hosts.
pub(super) fn configured_hosts(urls: &[&str]) -> anyhow::Result<Vec<String>> {
    use anyhow::Context as _;
    urls.iter()
        .map(|value| {
            let url = url::Url::parse(value).context("invalid internal MCP egress URL")?;
            Ok(url
                .host_str()
                .context("internal MCP egress URL needs a host")?
                .to_owned())
        })
        .collect()
}

/// Build the internal endpoint with per-request session authentication.
pub(super) fn router<A: AgentSessionRepo + 'static>(
    authority: Arc<A>,
    hosts: Vec<String>,
    tools: InternalTools,
) -> Router {
    let mut hosts = hosts;
    hosts.extend([
        "localhost".into(),
        "127.0.0.1".into(),
        "gateway.macro.com".into(),
        "dev-gateway.macro.com".into(),
    ]);
    let mut config = StreamableHttpServerConfig::default().with_allowed_hosts(hosts);
    config.legacy_session_mode = false;
    config.json_response = true;
    let server = StreamableHttpService::new(
        move || Ok(tools.clone()),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    Router::new()
        .nest_service("/mcp/internal", server)
        .layer(middleware::from_fn_with_state(authority, authenticate))
}

async fn authenticate(session: AuthenticatedSession, mut request: Request, next: Next) -> Response {
    request.extensions_mut().insert(session);
    next.run(request).await
}

/// The code tools in the server's instructions, for a TypeScript session.
const TYPESCRIPT_CODE_TOOLS: &str = " macro_internal.ExecuteCode, macro_internal.DescribeCodeTools and macro_internal.ReadCodeDocs are available directly, without tool search. Follow their descriptions for the type-checked TypeScript main module, SDK entity indexes and symbol references, and persistent review workflow. Reuse indexes and references already in context.";

/// The same for a session whose programs the agent's permissions gate.
const DIALECT_CODE_TOOLS: &str = " macro_internal.ExecuteCode, macro_internal.DescribeCodeTools and macro_internal.ReadCodeDocs are available directly, without tool search. Follow their descriptions for programs that reach Macro through tools.<service>.<operation>(...) calls checked against this agent's permissions, with an optional TypeScript module for computation, their guides, and the persistent review workflow. Reuse guides already in context.";

#[derive(Clone)]
pub(super) struct InternalTools {
    pub(super) service: Arc<dyn SessionPullRequests>,
    pub(super) tasks: Arc<dyn SessionTasks>,
    pub(super) code_mode: Option<Arc<dyn SessionCodeMode>>,
    pub(super) cognition: Option<Arc<dyn Cognition>>,
    pub(super) reviews: Arc<OnceLock<ReviewService>>,
    pub(super) gate: Arc<dyn agent_inmem::domain::tool_gate::NativeToolGate>,
    /// Macro app origin, for links back to the calling session.
    pub(super) app_url: Arc<str>,
    /// Agent permissions, for `ShowPermissions` in sessions whose JavaScript
    /// tools programs they gate.
    pub(super) permissions: Option<Arc<dyn agent_permissions::domain::service::AgentPermissions>>,
}

impl InternalTools {
    /// The server's instructions for the caller's session: [`get_info`]'s,
    /// with the code tools described as the session's current kind defines
    /// them. Both handshakes (`initialize`, `discover`) answer with these.
    ///
    /// [`get_info`]: ServerHandler::get_info
    async fn caller_instructions(&self, extensions: &rmcp::model::Extensions) -> Option<String> {
        let instructions = self.get_info().instructions;
        let grant = extensions
            .get::<axum::http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<AuthenticatedSession>())
            .map(|AuthenticatedSession(grant)| grant);
        match grant {
            Some(grant) if self.code_mode_kind(grant).await == Some(CodeModeKind::Dialect) => {
                instructions.map(|text| text.replace(TYPESCRIPT_CODE_TOOLS, DIALECT_CODE_TOOLS))
            }
            _ => instructions,
        }
    }

    /// The code-mode kind of `session`'s current turn, resolved once for the
    /// turn by code mode; `None` without code mode or a person owner.
    async fn code_mode_kind(
        &self,
        session: &agent_session::domain::model::AgentSession,
    ) -> Option<CodeModeKind> {
        let code_mode = self.code_mode.as_ref()?;
        let owner = session.owner_user().ok()?;
        Some(code_mode.code_mode_kind(session.id, owner).await)
    }

    /// `ShowPermissions`' context when a turn of `kind` is gated: it runs
    /// JavaScript tools programs, which the agent's permissions check.
    fn permission_tools(
        &self,
        session: &agent_session::domain::model::AgentSession,
        kind: Option<CodeModeKind>,
    ) -> Option<agent_permissions::inbound::toolset::PermissionToolContext> {
        let permissions = self.permissions.as_ref()?;
        if kind != Some(CodeModeKind::Dialect) {
            return None;
        }
        Some(agent_permissions::inbound::toolset::PermissionToolContext {
            service: Arc::clone(permissions),
            session: session.id,
            agent: session.bot_id,
            owner: session.owner_user().ok()?.clone(),
        })
    }
}

impl ServerHandler for InternalTools {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        info.server_info = rmcp::model::Implementation::new(
            agent_harness::domain::model::INTERNAL_MCP_NAME,
            env!("CARGO_PKG_VERSION"),
        )
        .with_title("Macro Internal MCP");
        info.instructions = Some(prompt::pull_requests::internal_mcp_instructions());
        info.instructions.as_mut().expect("instructions are set").push_str(
            " macro_internal.PresentReview presents editable email/calendar draft stacks or questions through the shared session stream. It completes immediately as Presented to the user and never waits for approval. Later account-holder decisions deliver typed review.decided and review.settled system events. GetReview reads saved drafts and outcomes by reviewId. DecideReview uses the same claim/execute path and requires a real request from the review’s account holder in the current turn; system notifications never authorize decisions. After presenting an import plan that is ready, ask \"Should I kick it off?\"; when the review’s account holder says yes, submit it with macro_internal.DecideReview. While it is still being made, do not ask: say they approve it on the card once it is ready.",
        );
        if self.code_mode.is_some() {
            info.instructions
                .as_mut()
                .expect("instructions are set")
                .push_str(TYPESCRIPT_CODE_TOOLS);
        }
        info
    }

    /// The server's instructions, with the code tools described as the
    /// session's current kind defines them.
    async fn initialize(
        &self,
        request: rmcp::model::InitializeRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::InitializeResult, rmcp::ErrorData> {
        if context.peer.peer_info().is_none() {
            context.peer.set_peer_info(request);
        }
        let mut info = self.get_info();
        info.instructions = self.caller_instructions(&context.extensions).await;
        Ok(info)
    }

    /// The 2026-07-28 lifecycle's handshake, which clients send instead of
    /// `initialize`. rmcp's default answers it from `get_info`, which always
    /// describes TypeScript code mode.
    async fn discover(
        &self,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::DiscoverResult, rmcp::ErrorData> {
        let mut info = self.get_info();
        info.instructions = self.caller_instructions(&context.extensions).await;
        let mut result = rmcp::model::DiscoverResult::from_server_info(
            self.supported_protocol_versions().into_owned(),
            info,
        );
        // The instructions depend on whose session is asking.
        result.cache_scope = rmcp::model::CacheScope::Private;
        Ok(result)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        let mut definitions: Vec<_> = toolset()
            .tools
            .iter()
            .map(|(name, tool)| {
                Tool::new(
                    name.clone(),
                    tool.description.clone(),
                    Arc::new(tool.input_schema.clone()),
                )
                .with_title(tool.annotations.title)
                .annotate(
                    ToolAnnotations::with_title(tool.annotations.title)
                        .read_only(tool.annotations.kind.read_only_hint())
                        .destructive(tool.annotations.kind.destructive_hint())
                        .idempotent(tool.annotations.idempotent)
                        .open_world(tool.annotations.open_world),
                )
            })
            .collect();
        if self.code_mode.is_some() {
            let grant = context
                .extensions
                .get::<axum::http::request::Parts>()
                .and_then(|parts| parts.extensions.get::<AuthenticatedSession>())
                .map(|AuthenticatedSession(grant)| grant);
            // The turn's kind picks ExecuteCode's shape and whether
            // ShowPermissions is offered; with no session, today's tools.
            let kind = match grant {
                Some(grant) => self.code_mode_kind(grant).await,
                None => None,
            };
            let tools = agent_code_mode::inbound::toolset::session_toolset(
                kind.unwrap_or(CodeModeKind::TypeScript),
            );
            if let Some(grant) = grant
                && self.permission_tools(grant, kind).is_some()
            {
                definitions.extend(
                    agent_permissions::inbound::toolset::toolset()
                        .tools
                        .iter()
                        .map(|(name, tool)| {
                            Tool::new(
                                name.clone(),
                                tool.description.clone(),
                                Arc::new(tool.input_schema.clone()),
                            )
                            .with_title(tool.annotations.title)
                            .annotate(
                                ToolAnnotations::with_title(tool.annotations.title)
                                    .read_only(tool.annotations.kind.read_only_hint())
                                    .destructive(tool.annotations.kind.destructive_hint())
                                    .idempotent(tool.annotations.idempotent)
                                    .open_world(tool.annotations.open_world),
                            )
                        }),
                );
            }
            definitions.extend(tools.tools.iter().map(|(name, tool)| {
                Tool::new(
                    name.clone(),
                    tool.description.clone(),
                    Arc::new(tool.input_schema.clone()),
                )
                .with_title(tool.annotations.title)
                .annotate(
                    ToolAnnotations::with_title(tool.annotations.title)
                        .read_only(tool.annotations.kind.read_only_hint())
                        .destructive(tool.annotations.kind.destructive_hint())
                        .idempotent(tool.annotations.idempotent)
                        .open_world(tool.annotations.open_world),
                )
            }));
        }
        definitions.extend(
            agent_code_mode::inbound::reviews::toolset()
                .tools
                .iter()
                .map(|(name, tool)| {
                    Tool::new(
                        name.clone(),
                        tool.description.clone(),
                        Arc::new(tool.input_schema.clone()),
                    )
                    .with_title(tool.annotations.title)
                    .annotate(
                        ToolAnnotations::with_title(tool.annotations.title)
                            .read_only(tool.annotations.kind.read_only_hint())
                            .destructive(tool.annotations.kind.destructive_hint())
                            .idempotent(tool.annotations.idempotent)
                            .open_world(tool.annotations.open_world),
                    )
                }),
        );
        for tool in &mut definitions {
            // ShowPermissions spends nobody's access: it shows the person
            // controls they use with their own session.
            if !matches!(
                tool.name.as_ref(),
                "DescribeCodeTools" | "ReadCodeDocs" | "ExecuteCode" | "ShowPermissions"
            ) {
                ai_toolset::actor::add_actor_schema(Arc::make_mut(&mut tool.input_schema));
            }
        }
        Ok(ListToolsResult {
            tools: definitions,
            ..Default::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<CallToolResponse, rmcp::ErrorData> {
        // The in-process agent sends its turn's trace context in `_meta`, so
        // a code execution and the SDK calls under it join the session trace.
        let span = tracing::info_span!(
            "internal_mcp.call_tool",
            mcp.tool.name = %request.name,
            agent_session_id = tracing::field::Empty,
        );
        genai_telemetry::propagation::set_parent_from_mcp(&span, &context.meta);
        // A turn whose content stays off traces asks the same of its tools.
        let withheld = genai_telemetry::propagation::mcp_withholds_content(&context.meta);
        genai_telemetry::withhold_content_if(
            withheld,
            self.run_tool(request, context).instrument(span),
        )
        .await
    }
}

impl InternalTools {
    async fn run_tool(
        &self,
        mut request: CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<CallToolResponse, rmcp::ErrorData> {
        let AuthenticatedSession(grant) = context
            .extensions
            .get::<axum::http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<AuthenticatedSession>())
            .ok_or_else(|| {
                rmcp::ErrorData::invalid_request("Missing session authorization", None)
            })?;
        tracing::Span::current().record("agent_session_id", tracing::field::display(grant.id));
        // Resolve actor choices from a user-owned session and its verified turn.
        // Sessions owned by anything else have no account authority.
        let owner = grant
            .owner_user()
            .map_err(|error| rmcp::ErrorData::invalid_request(error.to_string(), None))?;
        let mut acting_user = owner.clone();
        if request.name.as_ref() == "ShowPermissions" {
            let kind = self.code_mode_kind(grant).await;
            let Some(permission_context) = self.permission_tools(grant, kind) else {
                return Ok(CallToolResult::error(vec![ContentBlock::text(
                    "ShowPermissions is not available in this session.",
                )])
                .into());
            };
            // Clients that send every call an account choice may send one
            // here too; it has nothing to choose.
            let mut arguments = request.arguments.unwrap_or_default();
            arguments.remove("acting_as");
            let result = agent_permissions::inbound::toolset::toolset()
                .try_tool_call(
                    permission_context,
                    RequestContext::new(owner.clone()).with_genai_telemetry(false),
                    &request.name,
                    &serde_json::Value::Object(arguments),
                )
                .await
                .map_err(|error| rmcp::ErrorData::invalid_params(error.to_string(), None))?;
            let result = match result {
                Ok(value) => CallToolResult::structured(value),
                Err(error) => CallToolResult::error(vec![ContentBlock::text(error.description)]),
            };
            return Ok(result.into());
        }
        if !matches!(
            request.name.as_ref(),
            "ExecuteCode" | "DescribeCodeTools" | "ReadCodeDocs"
        ) {
            let arguments = serde_json::Value::Object(request.arguments.take().unwrap_or_default());
            let (_, cleaned) = match ai_toolset::actor::ToolActor::take(&arguments) {
                Ok(selection) => selection,
                Err(error) => {
                    return Ok(
                        CallToolResult::error(vec![ContentBlock::text(error.to_string())]).into(),
                    );
                }
            };
            use agent_inmem::domain::tool_gate::NativeToolVerdict;
            match self
                .gate
                .check(grant.id, request.name.as_ref(), &arguments)
                .await
            {
                NativeToolVerdict::RunAs(user) => acting_user = user,
                NativeToolVerdict::Refuse(reason) => {
                    return Ok(CallToolResult::error(vec![ContentBlock::text(reason)]).into());
                }
                NativeToolVerdict::Run => {}
            }
            request.arguments = cleaned.as_object().cloned();
        }
        let review_tools = agent_code_mode::inbound::reviews::toolset();
        if review_tools.tools.contains_key(request.name.as_ref()) {
            let service = self.reviews.get().ok_or_else(|| {
                rmcp::ErrorData::internal_error("Review service is unavailable", None)
            })?;
            let result = review_tools
                .try_tool_call(
                    ReviewToolContext {
                        service: service.clone(),
                        session: grant.clone(),
                    },
                    RequestContext::new(acting_user.clone()).with_genai_telemetry(false),
                    &request.name,
                    &serde_json::Value::Object(request.arguments.unwrap_or_default()),
                )
                .await
                .map_err(refused_call)?;
            let result = match result {
                Ok(value) => CallToolResult::structured(value),
                Err(error) => CallToolResult::error(vec![ContentBlock::text(error.description)]),
            };
            return Ok(result.into());
        }
        if let Some(code_mode) = &self.code_mode
            && matches!(
                request.name.as_ref(),
                "ExecuteCode" | "DescribeCodeTools" | "ReadCodeDocs"
            )
            && let Some(kind) = self.code_mode_kind(grant).await
        {
            // The turn's tools, whatever the agent's tool list says: a call
            // of the other kind fails to decode, or execute refuses it.
            let tools = agent_code_mode::inbound::toolset::session_toolset(kind);
            if tools.tools.contains_key(request.name.as_ref()) {
                // The session actor meters the outer MCP call. Only SDK calls
                // bypass ACP and retain the toolset's own telemetry.
                let mut request_context =
                    RequestContext::new(acting_user.clone()).with_genai_telemetry(false);
                request_context.cancel = context.ct.clone();
                let result = tools
                    .try_tool_call(
                        CodeModeToolContext {
                            service: code_mode.clone(),
                            session: grant.clone(),
                            cognition: self.cognition.clone(),
                            kind,
                        },
                        request_context,
                        &request.name,
                        &serde_json::Value::Object(request.arguments.unwrap_or_default()),
                    )
                    .await
                    .map_err(refused_call)?;
                let result = match result {
                    // A failed program is a completed execution with a receipt.
                    // MCP errors discard structured content in some runtimes.
                    Ok(value) => code_result(value),
                    Err(error) => {
                        CallToolResult::error(vec![ContentBlock::text(error.description)])
                    }
                };
                return Ok(result.into());
            }
        }
        let result = toolset()
            .try_tool_call(
                SessionToolContext {
                    service: self.service.clone(),
                    tasks: self.tasks.clone(),
                    session: grant.id,
                    session_url: format!(
                        "{}/app/agent/{}",
                        self.app_url.trim_end_matches('/'),
                        grant.id
                    ),
                },
                RequestContext::new(acting_user.clone()),
                &request.name,
                &serde_json::Value::Object(request.arguments.unwrap_or_default()),
            )
            .await
            .map_err(|error| match error {
                ai_toolset::ToolSetError::Deserialization(error) => invalid_arguments(error),
                ai_toolset::ToolSetError::NotFound(message) => {
                    rmcp::ErrorData::resource_not_found(message, None)
                }
            })?;
        let result = match result {
            Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error.description)]),
        };
        Ok(result.into())
    }
}

/// rmcp's error for a call a toolset refused before running it, for the
/// review and code-mode tools; the session tools map a missing tool to
/// `resource_not_found` themselves.
fn refused_call(error: ai_toolset::ToolSetError) -> rmcp::ErrorData {
    match error {
        ai_toolset::ToolSetError::Deserialization(error) => invalid_arguments(error),
        error => rmcp::ErrorData::invalid_params(error.to_string(), None),
    }
}

/// A tool call whose arguments don't fit, as rmcp returns and logs it.
/// serde quotes the value it refused, so inside
/// `genai_telemetry::withhold_content` it says only what the input wanted;
/// the model still has the tool's schema to correct them by.
fn invalid_arguments(error: serde_json::Error) -> rmcp::ErrorData {
    let message = if genai_telemetry::content_withheld() {
        format!(
            "error deserializing tool call (possible hallucination): {}; the value is withheld with the call's content",
            misfit_without_value(&error)
        )
    } else {
        ai_toolset::ToolSetError::Deserialization(error).to_string()
    };
    rmcp::ErrorData::invalid_params(message, None)
}

/// serde's account of arguments that don't fit, without the value. Its own
/// messages say what came (`string "…"` quotes it), then what the input
/// wanted, which comes from the tool's input type, as does the name of a
/// missing or repeated field. Arguments are read from a parsed value, so
/// there is no line or column to give. What was wanted is kept only in
/// serde's own shapes (`names_list`, `plain_description`); a message of any
/// other shape, such as a custom one, says only its kind. A custom message
/// in serde's shape that put the value, unquoted, after "expected" would
/// pass; the tool inputs here never build one.
fn misfit_without_value(error: &serde_json::Error) -> String {
    let text = error.to_string();
    let field = |prefix: &str| {
        text.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix('`'))
            .filter(|name| {
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
            .map(|name| format!("{prefix}{name}`"))
    };
    if let Some(field) = field("missing field `").or_else(|| field("duplicate field `")) {
        return field;
    }
    for (kind, fits) in [
        ("invalid type", plain_description as fn(&str) -> bool),
        ("invalid value", plain_description),
        ("invalid length", plain_description),
        ("unknown variant", names_list),
        ("unknown field", names_list),
    ] {
        let Some(rest) = text.strip_prefix(kind) else {
            continue;
        };
        // The last separator: the value can hold the words too. A name
        // serde quotes raw can end the message as well, when nothing fits
        // ("there are no fields"), so what follows must be serde's shape.
        return match rest.rsplit_once(", expected ") {
            Some((_, wanted)) if fits(wanted) => format!("{kind}, expected {wanted}"),
            _ => kind.to_owned(),
        };
    }
    format!("a {:?} error", error.classify())
}

/// A type's own description of what it reads (`u64`, `a sequence`,
/// `struct ExecuteCode`): no quotes, so no quoted value.
fn plain_description(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _,.:<>()-".contains(c))
}

/// serde's list of the names that fit, each from the input type:
/// `` `a` ``, `` `a` or `b` ``, or `` one of `a`, `b`, `c` ``.
fn names_list(text: &str) -> bool {
    let list = text.strip_prefix("one of ").unwrap_or(text);
    list.split(", ")
        .flat_map(|part| part.split(" or "))
        .all(|name| {
            name.strip_prefix('`')
                .and_then(|name| name.strip_suffix('`'))
                .is_some_and(|name| {
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
                })
        })
}

/// The receipt as structured content, which Macro's own agent reads with its
/// `modelMedia`; other clients read the text and image blocks, so the pixels
/// reach them as images rather than base64 text.
fn code_result(value: serde_json::Value) -> CallToolResult {
    let mut text = value.clone();
    let media = text
        .as_object_mut()
        .and_then(|object| object.remove("modelMedia"));
    let mut content = vec![ContentBlock::text(text.to_string())];
    for image in media
        .as_ref()
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(data) = image.get("data").and_then(serde_json::Value::as_str) {
            content.push(ContentBlock::image(data, "image/png"));
        }
    }
    let mut result = CallToolResult::success(content);
    result.structured_content = Some(value);
    result
}
