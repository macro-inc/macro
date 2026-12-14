use crate::mcp_response_errors::{McpMethod, log_error_response};
use crate::public_mcp::analytics::{
    McpAnalytics, McpAnalyticsEvent, McpClientSignals, SERVER_NAME, ToolCallOutcome,
};
use crate::public_mcp::events::{self, McpEvents};
use crate::public_mcp::markdown_images::MarkdownImageResolver;
use crate::public_mcp::tool_response::tool_result_with_media;
use agent_code_mode_core::{CodeModeKind, UserCodeMode};
use agent_code_mode_inbound::toolset::{
    UserCodeModeToolContext, permissions::execute_code_kind, user_permissions::user_session_toolset,
};
use agent_inmem_core::tool_mode::ToolMode;
use ai_toolset::ToolCaller;
use ai_toolset::{AsyncToolCollection, RequestContext, ToolSet};
use cognition_core::Cognition;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_auth_proxy::inbound::middleware::{CredentialRecheck, McpCallerIds};
use rmcp::{
    handler::server::ServerHandler,
    model::{
        CacheScope, CallToolResult, ContentBlock, CustomRequest, CustomResult, DiscoverResult,
        ExtensionCapabilities, Icon, InitializeRequestParams, InitializeResult, ListToolsResult,
        PaginatedRequestParams, ProtocolVersion, ServerCapabilities, ServerConfig, Tool,
        ToolAnnotations,
    },
};
use std::{borrow::Cow, sync::Arc, time::Instant};
use tracing::Instrument as _;
use webhook_core::mcp::models::McpDeliveryProfile;

/// The newest MCP protocol revision this server answers. Raising it opts the
/// server into that revision's lifecycle (2026-07-28 replaced `initialize` with
/// `server/discover`): first teach the test `every_handshake_describes_the_listed_tools`
/// its handshake, and make sure each one serves `instructions` for the caller's mode.
const NEWEST_PROTOCOL_VERSION: ProtocolVersion = ProtocolVersion::V_2026_07_28;

/// Maps our protocol-agnostic annotations onto the MCP wire representation.
///
/// [`ToolKind`](ai_toolset::ToolKind) collapses `readOnlyHint`/`destructiveHint`
/// into one choice, so this is the only place the two booleans are derived —
/// they can never disagree.
fn mcp_annotations(annotations: &ai_toolset::ToolAnnotations) -> ToolAnnotations {
    ToolAnnotations::with_title(annotations.title)
        .read_only(annotations.kind.read_only_hint())
        .destructive(annotations.kind.destructive_hint())
        .idempotent(annotations.idempotent)
        .open_world(annotations.open_world)
}

fn definitions<Context>(toolset: &AsyncToolCollection<Context>) -> impl Iterator<Item = Tool> + '_ {
    toolset.tools.iter().map(|(key, value)| {
        Tool::new(
            key.to_owned(),
            value.description.to_owned(),
            Arc::new(value.input_schema.clone()),
        )
        .with_title(value.annotations.title)
        .annotate(mcp_annotations(&value.annotations))
    })
}

/// A tool context that runs its tools for the caller the request authenticated.
pub trait CalledBy {
    /// Run mutating tools for `caller`, still on the authenticated user's behalf.
    fn called_by(self, caller: &ToolCaller) -> impl Future<Output = Self> + Send;
}

impl CalledBy for agent_tools::ToolServiceContext {
    async fn called_by(self, caller: &ToolCaller) -> Self {
        self.for_caller(caller).await
    }
}

impl CalledBy for () {
    async fn called_by(self, _caller: &ToolCaller) -> Self {}
}

/// Code mode: `tools/list` is the SDK entrypoints only.
pub struct CodeModeSurface {
    /// `ExecuteCode`, `DescribeCodeTools` and `ReadCodeDocs`.
    pub tools: Arc<AsyncToolCollection<UserCodeModeToolContext>>,
    /// User-scoped execution.
    pub service: Arc<dyn UserCodeMode>,
    /// Jev, for selecting documentation by task.
    pub cognition: Option<Arc<dyn Cognition>>,
}

/// MCP server handler that extracts authenticated user identity from HTTP
/// request parts injected by rmcp's `StreamableHttpService`.
#[allow(
    dead_code,
    reason = "fields used via ServerHandler trait impl dispatched by rmcp"
)]
pub struct AuthenticatedToolService<Context> {
    toolset: Arc<AsyncToolCollection<Context>>,
    context: Context,
    /// Base URL of the Macro web app used to build links to Macro items in MCP
    /// responses (e.g. `https://macro.com`). Resolved at startup from `AppServiceUrl`.
    item_base_url: String,
    /// Static file CDN used for attachments returned by authorized channel reads.
    static_file_base_url: url::Url,
    /// Present when this deployment can run code.
    code_mode: Option<Arc<CodeModeSurface>>,
    /// Records sessions and tool calls to product analytics.
    analytics: McpAnalytics,
    /// MCP Events, when this deployment offers them.
    events: Option<Arc<McpEvents>>,
}

impl<Context> AuthenticatedToolService<Context> {
    /// Creates a new authenticated tool service.
    pub fn new(
        toolset: Arc<AsyncToolCollection<Context>>,
        context: Context,
        item_base_url: String,
        static_file_base_url: url::Url,
        analytics: McpAnalytics,
    ) -> Self {
        Self {
            toolset,
            context,
            item_base_url,
            static_file_base_url,
            code_mode: None,
            analytics,
            events: None,
        }
    }

    /// Offer code mode to every client that accepts it.
    pub fn with_code_mode(mut self, code_mode: Arc<CodeModeSurface>) -> Self {
        self.code_mode = Some(code_mode);
        self
    }

    /// Offer MCP Events to every client but ChatGPT's direct connection, for
    /// users it is on for.
    pub fn with_events(mut self, events: Arc<McpEvents>) -> Self {
        self.events = Some(events);
        self
    }

    /// Events for this request: none for a client that may be ChatGPT
    /// connecting directly, which cannot follow MCP's, nor for a user MCP
    /// Events is off for, or whose rollout can't be read.
    async fn events_for(&self, extensions: &rmcp::model::Extensions) -> Option<&Arc<McpEvents>> {
        if caller(extensions).is_ok_and(|caller| may_be_chatgpt(&caller)) {
            return None;
        }
        self.events_allowing(McpDeliveryProfile::Mcp, extensions)
            .await
    }

    /// The events, for a user whose rollout allows `profile`: MCP Events on,
    /// and for ChatGPT's profile `enable-mcp-events-chatgpt` too.
    async fn events_allowing(
        &self,
        profile: McpDeliveryProfile,
        extensions: &rmcp::model::Extensions,
    ) -> Option<&Arc<McpEvents>> {
        let events = self.events.as_ref()?;
        let user = Self::authenticated_user_id(extensions).ok()?;
        events
            .access_for(&user)
            .await
            .allows(profile)
            .then_some(events)
    }

    /// Events for a request under `profile`: the ChatGPT MCP Worker calls
    /// under ChatGPT's, and gets them whatever credential ChatGPT's token
    /// became, where the user's rollout allows ChatGPT's profile.
    async fn events_under(
        &self,
        profile: McpDeliveryProfile,
        extensions: &rmcp::model::Extensions,
    ) -> Option<&Arc<McpEvents>> {
        match profile {
            McpDeliveryProfile::Chatgpt => self.events_allowing(profile, extensions).await,
            McpDeliveryProfile::Mcp => self.events_for(extensions).await,
        }
    }

    fn tool_definitions(&self) -> Vec<Tool> {
        definitions(&self.toolset).collect()
    }

    /// Tools listed for a mode. Code mode lists only its own tools
    /// (`ExecuteCode`, `DescribeCodeTools`, `ReadCodeDocs`), and only those
    /// can be called in it.
    fn tool_definitions_for(&self, mode: ToolMode) -> Vec<Tool> {
        match (mode, &self.code_mode) {
            (ToolMode::Code, Some(code_mode)) => definitions(&code_mode.tools).collect(),
            _ => self.tool_definitions(),
        }
    }

    /// The mode for one request: code mode wherever this deployment can run
    /// code, except for ChatGPT, whose plugin directory refuses generic
    /// executors.
    fn tool_mode(&self, extensions: &rmcp::model::Extensions) -> ToolMode {
        if self.code_mode.is_none()
            || caller(extensions).is_ok_and(|caller| may_be_chatgpt(&caller))
        {
            ToolMode::Standard
        } else {
            ToolMode::Code
        }
    }

    /// The server instructions for a mode, the same for every handshake
    /// (`initialize`, `server/discover`). They name only the tools
    /// `tool_definitions_for` lists in that mode.
    fn instructions(&self, mode: ToolMode, kind: CodeModeKind) -> String {
        let base_url = self.item_base_url.trim_end_matches('/');
        let surface = match (mode, &self.code_mode, kind) {
            (ToolMode::Code, Some(_), CodeModeKind::TypeScript) => {
                include_str!("code_mode_instructions.md")
            }
            // A managed session on a permissions turn writes the SDK language.
            (ToolMode::Code, Some(_), CodeModeKind::Permissions) => {
                include_str!("code_mode_permissions_instructions.md")
            }
            _ => include_str!("direct_tools_instructions.md"),
        };
        format!("{}\n\n{}", surface.trim(), mcp_instructions(base_url))
    }

    /// The instructions a handshake gets: by the caller's mode, and for a
    /// managed session on a permissions turn, the SDK language's.
    async fn handshake_instructions(&self, extensions: &rmcp::model::Extensions) -> String {
        let mode = self.tool_mode(extensions);
        let kind = match (mode, &self.code_mode) {
            (ToolMode::Code, Some(code_mode)) => code_mode_kind(code_mode, extensions).await,
            _ => CodeModeKind::TypeScript,
        };
        self.instructions(mode, kind)
    }

    fn authenticated_user_id(
        extensions: &rmcp::model::Extensions,
    ) -> Result<MacroUserIdStr<'static>, rmcp::ErrorData> {
        extensions
            .get::<http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<MacroUserIdStr<'static>>().cloned())
            .ok_or_else(|| {
                rmcp::ErrorData::internal_error("missing user identity — is auth configured?", None)
            })
    }

    fn client_signals(extensions: &rmcp::model::Extensions) -> McpClientSignals {
        McpClientSignals::from_request_parts(extensions.get::<http::request::Parts>())
    }
}

/// The credential the bearer middleware authenticated the request with, to
/// check again while a stream stays open. Every authenticated request
/// carries one.
fn credential(extensions: &rmcp::model::Extensions) -> Result<CredentialRecheck, rmcp::ErrorData> {
    extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<CredentialRecheck>().cloned())
        .ok_or_else(|| {
            rmcp::ErrorData::internal_error("missing credential — is auth configured?", None)
        })
}

/// The caller the bearer middleware authenticated the request as. Every
/// authenticated request carries one; there is no default to fall back to.
/// Nothing the request says for itself (headers, arguments) can name a bot.
fn caller(extensions: &rmcp::model::Extensions) -> Result<ToolCaller, rmcp::ErrorData> {
    extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<ToolCaller>().cloned())
        .ok_or_else(|| {
            rmcp::ErrorData::internal_error("missing tool caller — is auth configured?", None)
        })
}

/// The span over one public MCP tool call, with the opaque ids that tie it to
/// its caller: the user's FusionAuth id, the OAuth client's id and registered
/// name, or the agent a credential was signed for. Never the Macro user id,
/// which is an email.
fn tool_call_span(
    tool_name: &str,
    mode: ToolMode,
    extensions: &rmcp::model::Extensions,
) -> tracing::Span {
    let CallerFields {
        ids,
        caller_kind,
        client_name,
        agent_id,
    } = caller_fields(extensions);
    tracing::info_span!(
        "public_mcp.call_tool",
        mcp.tool.name = %tool_name,
        mcp.tool_mode = match mode {
            ToolMode::Standard => "standard",
            ToolMode::Code => "code",
        },
        mcp.caller = caller_kind,
        mcp.client.id = ids.oauth_client_id.as_deref(),
        mcp.client.name = client_name.as_deref(),
        agent_id = agent_id.as_deref(),
        fusionauth_user_id = ids.fusionauth_user_id.as_deref(),
        mcp.outcome = tracing::field::Empty,
    )
}

/// The span over one `events/*` request, with the same opaque caller ids as
/// a tool call's. For `events/stream` it lasts as long as the stream.
fn events_span(extensions: &rmcp::model::Extensions) -> tracing::Span {
    let CallerFields {
        ids,
        caller_kind,
        client_name,
        agent_id,
    } = caller_fields(extensions);
    tracing::info_span!(
        "public_mcp.events",
        mcp.events.method = tracing::field::Empty,
        mcp.events.profile = tracing::field::Empty,
        mcp.event.name = tracing::field::Empty,
        mcp.events.sources = tracing::field::Empty,
        mcp.caller = caller_kind,
        mcp.client.id = ids.oauth_client_id.as_deref(),
        mcp.client.name = client_name.as_deref(),
        agent_id = agent_id.as_deref(),
        fusionauth_user_id = ids.fusionauth_user_id.as_deref(),
        mcp.outcome = tracing::field::Empty,
    )
}

/// Who a request came from, as opaque ids.
struct CallerFields {
    ids: McpCallerIds,
    caller_kind: &'static str,
    client_name: Option<String>,
    agent_id: Option<String>,
}

fn caller_fields(extensions: &rmcp::model::Extensions) -> CallerFields {
    let parts = extensions.get::<http::request::Parts>();
    let ids = parts
        .and_then(|parts| parts.extensions.get::<McpCallerIds>())
        .cloned()
        .unwrap_or_default();
    let caller = parts.and_then(|parts| parts.extensions.get::<ToolCaller>());
    let (caller_kind, client_name, agent_id) = match caller {
        Some(ToolCaller::McpClient { name }) => ("oauth_client", name.clone(), None),
        Some(ToolCaller::ApiKey) => ("api_key", None, None),
        Some(ToolCaller::Agent(agent)) => ("agent", None, Some(agent.to_string())),
        None => ("none", None, None),
    };
    CallerFields {
        ids,
        caller_kind,
        client_name,
        agent_id,
    }
}

/// Tools ChatGPT is never offered. Each one runs code or hands an open-ended
/// task to an agent, and the plugin directory refuses generic executors.
const HIDDEN_FROM_CHATGPT: [&str; 3] = [
    "CreateAgentSession",
    "DispatchCodingAgent",
    "ManageAgentSession",
];

/// Whether an OAuth caller might be ChatGPT: registered under its name, or
/// holding a token with no recorded client, which gets ChatGPT's surface until
/// the next refresh records one. The name is self-reported, which is fine here:
/// this picks how tools are presented and grants nothing. A client naming
/// itself ChatGPT trades code mode for the direct native tools, which reach
/// the same data the SDK does, and loses the tools above.
fn may_be_chatgpt(caller: &ToolCaller) -> bool {
    match caller {
        ToolCaller::McpClient { name: None } => true,
        ToolCaller::McpClient { name: Some(name) } => name.eq_ignore_ascii_case("chatgpt"),
        ToolCaller::Agent(_) | ToolCaller::ApiKey => false,
    }
}

#[cfg(test)]
mod test;

/// The server instructions' shared rules, and how the areas MCP clients write
/// into work, from the SDK's `@agent` guidance.
fn mcp_instructions(base_url: &str) -> String {
    format!(
        "{}{}",
        agent_prompts::mcp_instructions(base_url),
        agent_code_mode_core::mcp_guides()
    )
}

impl<Context> ServerHandler for AuthenticatedToolService<Context>
where
    Context: Clone + Send + Sync + MarkdownImageResolver + CalledBy + 'static,
{
    fn get_info(&self) -> ServerConfig {
        // MCP Events is offered per caller, by `info_for`.
        let capabilities = ServerCapabilities::builder().enable_tools().build();
        let mut info = ServerConfig::new(capabilities);
        let base_url = self.item_base_url.trim_end_matches('/');
        info.server_info = rmcp::model::Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION"))
            .with_title("Macro")
            .with_description(
                "Search, read, and create content across documents, emails, and messages in Macro.",
            )
            // The same icon the web app's <link rel="icon"> points at, so the
            // server shows up in MCP clients with the Macro favicon.
            .with_icons(vec![
                Icon::new(format!("{base_url}/app/macro-favicon.svg"))
                    .with_mime_type("image/svg+xml")
                    .with_sizes(vec!["any".to_owned()]),
            ]);
        // The direct tools' text. What a caller is told comes from
        // `instructions`, in `initialize` and `discover`, by the caller's mode.
        info.instructions = Some(self.instructions(ToolMode::Standard, CodeModeKind::TypeScript));
        info
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<InitializeResult, rmcp::ErrorData> {
        let user_id = Self::authenticated_user_id(&context.extensions)
            .inspect_err(|error| log_error_response(McpMethod::Initialize, error))?;
        // The handshake names the client, so sessions are counted per client
        // here and in `discover`.
        self.analytics.record(
            user_id.clone(),
            Self::client_signals(&context.extensions),
            McpAnalyticsEvent::Initialize {
                client_name: request.client_info.name.clone(),
                client_version: request.client_info.version.clone(),
                protocol_version: request.protocol_version.to_string(),
            },
        );
        if context.peer.peer_info().is_none() {
            context.peer.set_peer_info(request);
        }
        let mut info = self.info_for(&context.extensions).await;
        info.instructions = Some(self.handshake_instructions(&context.extensions).await);
        Ok(info)
    }

    /// The protocol revisions this server answers. Capped, so an rmcp upgrade
    /// cannot opt it into a revision whose lifecycle it has not been tested
    /// against.
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(ProtocolVersion::known_up_to(&NEWEST_PROTOCOL_VERSION))
    }

    /// The 2026-07-28 lifecycle's handshake, which clients send instead of
    /// `initialize`. rmcp's default answers it from `get_info`, which would
    /// describe the direct tools to a client listed only the code-mode ones.
    async fn discover(
        &self,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<DiscoverResult, rmcp::ErrorData> {
        let user_id = Self::authenticated_user_id(&context.extensions)
            .inspect_err(|error| log_error_response(McpMethod::Discover, error))?;
        // This revision's clients never send `initialize`; they name
        // themselves in the request's `_meta`.
        if let Some(client) = context.meta.client_info() {
            self.analytics.record(
                user_id,
                Self::client_signals(&context.extensions),
                McpAnalyticsEvent::Initialize {
                    client_name: client.name,
                    client_version: client.version,
                    protocol_version: context
                        .meta
                        .protocol_version()
                        .map(|version| version.to_string())
                        .unwrap_or_default(),
                },
            );
        }
        let mut info = self.info_for(&context.extensions).await;
        info.instructions = Some(self.handshake_instructions(&context.extensions).await);
        let mut result =
            DiscoverResult::from_server_info(self.supported_protocol_versions().into_owned(), info);
        // The instructions depend on who is asking (rmcp's default too; kept
        // explicit so it can't change under us).
        result.cache_scope = CacheScope::Private;
        Ok(result)
    }

    async fn on_custom_request(
        &self,
        request: CustomRequest,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<CustomResult, rmcp::ErrorData> {
        self.custom_request(request, context)
            .await
            .inspect_err(|error| {
                // How that request normally goes, not a failure.
                if !events::is_confirm_step(error) {
                    log_error_response(McpMethod::Custom, error);
                }
            })
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        self.tool_list(request, context)
            .await
            .inspect_err(|error| log_error_response(McpMethod::ListTools, error))
    }

    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        self.tool_call(request, context)
            .await
            .inspect_err(|error| log_error_response(McpMethod::CallTool, error))
    }
}

impl<Context> AuthenticatedToolService<Context>
where
    Context: Clone + Send + Sync + MarkdownImageResolver + CalledBy + 'static,
{
    async fn custom_request(
        &self,
        request: CustomRequest,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<CustomResult, rmcp::ErrorData> {
        let CustomRequest { method, params, .. } = request;
        let (profile, events_method) = events::split_profile(&method);
        let events = if events_method.starts_with(events::METHOD_PREFIX) {
            self.events_under(profile, &context.extensions).await
        } else {
            None
        };
        let Some(events) = events else {
            return Err(rmcp::ErrorData::new(
                rmcp::model::ErrorCode::METHOD_NOT_FOUND,
                method,
                None,
            ));
        };
        let user = Self::authenticated_user_id(&context.extensions)?;
        let credential = credential(&context.extensions)?;
        let request_id = serde_json::to_value(&context.id)
            .map_err(|error| rmcp::ErrorData::internal_error(error.to_string(), None))?;
        events::handle(
            events,
            &method,
            params,
            events::RequestScope {
                user,
                request_id,
                extensions: &context.extensions,
                sink: &context.peer,
                credential,
                cancel: context.ct.clone(),
                span: events_span(&context.extensions),
            },
        )
        .await
    }

    async fn tool_list(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<ListToolsResult, rmcp::ErrorData> {
        Self::authenticated_user_id(&context.extensions)?;
        let mode = self.tool_mode(&context.extensions);
        let mut tools = match (mode, &self.code_mode) {
            // A managed session's permissions turn lists its own ExecuteCode;
            // every other caller lists what it always has.
            (ToolMode::Code, Some(code_mode)) => {
                match code_mode_kind(code_mode, &context.extensions).await {
                    CodeModeKind::TypeScript => self.tool_definitions_for(mode),
                    kind => definitions(&user_session_toolset(kind)).collect(),
                }
            }
            _ => self.tool_definitions_for(mode),
        };
        if caller(&context.extensions).is_ok_and(|caller| may_be_chatgpt(&caller)) {
            tools.retain(|tool| !HIDDEN_FROM_CHATGPT.contains(&tool.name.as_ref()));
        }

        Ok(ListToolsResult {
            tools,
            ..Default::default()
        })
    }

    async fn tool_call(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        let user_id = Self::authenticated_user_id(&context.extensions)?;
        let started = Instant::now();
        // Bounded: an unknown tool's name is whatever the client sent.
        let tool_name: String = request.name.chars().take(128).collect();

        let span = tool_call_span(
            &tool_name,
            self.tool_mode(&context.extensions),
            &context.extensions,
        );
        let (outcome, result) = self
            .run_tool(user_id.clone(), request, &context)
            .instrument(span.clone())
            .await;
        span.record("mcp.outcome", outcome.as_str());

        self.analytics.record(
            user_id,
            Self::client_signals(&context.extensions),
            McpAnalyticsEvent::ToolCall {
                tool_name,
                outcome,
                duration: started.elapsed(),
            },
        );
        result.map(Into::into)
    }
}

impl<Context> AuthenticatedToolService<Context>
where
    Context: Clone + Send + Sync + MarkdownImageResolver + CalledBy + 'static,
{
    /// The server's info for this request's caller, with MCP Events where
    /// [`Self::events_for`] offers them.
    async fn info_for(&self, extensions: &rmcp::model::Extensions) -> ServerConfig {
        let mut info = self.get_info();
        if self.events_for(extensions).await.is_some() {
            info.capabilities
                .extensions
                .get_or_insert_with(ExtensionCapabilities::new)
                .insert(events::EXTENSION_ID.to_owned(), serde_json::Map::new());
        }
        info
    }

    /// Runs one tool call and classifies how it ended, for analytics.
    async fn run_tool(
        &self,
        user_id: MacroUserIdStr<'static>,
        request: rmcp::model::CallToolRequestParams,
        context: &rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> (
        ToolCallOutcome,
        Result<rmcp::model::CallToolResult, rmcp::ErrorData>,
    ) {
        let mut request_context = RequestContext::new(user_id.clone());
        let caller = match caller(&context.extensions) {
            Ok(caller) => caller,
            Err(error) => return (ToolCallOutcome::InvalidRequest, Err(error)),
        };

        if may_be_chatgpt(&caller) && HIDDEN_FROM_CHATGPT.contains(&request.name.as_ref()) {
            return (
                ToolCallOutcome::InvalidRequest,
                Err(rmcp::ErrorData::resource_not_found(
                    format!("tool {} not found", request.name),
                    None,
                )),
            );
        }

        let mode = self.tool_mode(&context.extensions);
        if mode == ToolMode::Code
            && !self
                .code_mode
                .as_ref()
                .is_some_and(|code_mode| code_mode.tools.tools.contains_key(request.name.as_ref()))
        {
            return (
                ToolCallOutcome::InvalidRequest,
                Err(rmcp::ErrorData::resource_not_found(
                    format!(
                        "tool {} is not available in code mode: call ExecuteCode with the SDK \
                         instead (DescribeCodeTools lists what it can do)",
                        request.name
                    ),
                    None,
                )),
            );
        }

        let Some(arguments) = request.arguments.map(serde_json::Value::Object) else {
            return (
                ToolCallOutcome::InvalidRequest,
                Err(rmcp::ErrorData::invalid_params("No params provided", None)),
            );
        };

        if let Some(code_mode) = &self.code_mode
            && code_mode.tools.tools.contains_key(request.name.as_ref())
        {
            if mode != ToolMode::Code {
                return (
                    ToolCallOutcome::InvalidRequest,
                    Err(rmcp::ErrorData::resource_not_found(
                        format!("tool {} not found", request.name),
                        None,
                    )),
                );
            }
            request_context.cancel = context.ct.clone();
            let session = managed_session(&context.extensions);
            let turn_kind = code_mode_kind(code_mode, &context.extensions).await;
            let mut kind = turn_kind;
            // A call written for the other kind is told how to fix it; a
            // TypeScript run also takes an `sdk` program with no module
            // (`execute_code_kind`), so a client that listed the tools with
            // the flag on keeps working once it is off.
            if request.name.as_ref() == "ExecuteCode"
                && let Some(arguments) = arguments.as_object()
            {
                match execute_code_kind(turn_kind, arguments) {
                    Ok(decoder) => kind = decoder,
                    Err(refusal) => {
                        return (
                            ToolCallOutcome::ToolError,
                            Ok(CallToolResult::error(vec![ContentBlock::text(refusal)])),
                        );
                    }
                }
            }
            let tools = match kind {
                CodeModeKind::TypeScript => Arc::clone(&code_mode.tools),
                kind => Arc::new(user_session_toolset(kind)),
            };
            let call = tools.try_tool_call(
                UserCodeModeToolContext {
                    session,
                    service: code_mode.service.clone(),
                    cognition: code_mode.cognition.clone(),
                    caller,
                },
                request_context,
                &request.name,
                &arguments,
            );
            // A permissions program may wait for its owner's approval: keep
            // a client that asked for progress waiting meanwhile.
            let progress = (turn_kind == CodeModeKind::Permissions)
                .then(|| context.meta.get_progress_token())
                .flatten();
            let result = match keep_alive(call, progress, &context.peer).await {
                Ok(result) => result,
                Err(error) => {
                    return (
                        ToolCallOutcome::InvalidRequest,
                        Err(rmcp::ErrorData::invalid_params(error.to_string(), None)),
                    );
                }
            };
            return match result {
                Ok(value) => (
                    ToolCallOutcome::Success,
                    Ok(CallToolResult::structured(value)),
                ),
                // A failed program is a completed execution with a receipt.
                Err(error) => (
                    ToolCallOutcome::ToolError,
                    Ok(CallToolResult::error(vec![ContentBlock::text(
                        error.description,
                    )])),
                ),
            };
        }

        let result = match self
            .toolset
            .try_tool_call(
                self.context.clone().called_by(&caller).await,
                request_context,
                &request.name,
                &arguments,
            )
            .await
        {
            Ok(result) => result,
            Err(ai_toolset::ToolSetError::Deserialization(error)) => {
                return (
                    ToolCallOutcome::InvalidRequest,
                    Err(rmcp::ErrorData::parse_error(error.to_string(), None)),
                );
            }
            Err(ai_toolset::ToolSetError::NotFound(message)) => {
                return (
                    ToolCallOutcome::InvalidRequest,
                    Err(rmcp::ErrorData::resource_not_found(message, None)),
                );
            }
        };

        match result {
            Ok(value) => (
                ToolCallOutcome::Success,
                Ok(tool_result_with_media(
                    &self.context,
                    &user_id,
                    &request.name,
                    &self.static_file_base_url,
                    value,
                )
                .await),
            ),
            Err(error) => (
                ToolCallOutcome::ToolError,
                Ok(rmcp::model::CallToolResult::error(vec![
                    ContentBlock::text(error.description),
                ])),
            ),
        }
    }
}

/// The managed agent session the request's bearer was minted for, if any.
fn managed_session(extensions: &rmcp::model::Extensions) -> Option<uuid::Uuid> {
    extensions
        .get::<http::request::Parts>()
        .and_then(|parts| {
            parts
                .extensions
                .get::<mcp_auth_proxy::inbound::middleware::ManagedAgentSession>()
        })
        .map(|session| session.0)
}

/// The code-mode kind the request is held to: its managed session's turn's,
/// TypeScript for every caller without one. A managed session's credential
/// acts as its owner, so the owner's flag is read before the session's row.
async fn code_mode_kind(
    code_mode: &CodeModeSurface,
    extensions: &rmcp::model::Extensions,
) -> CodeModeKind {
    let Some(session) = managed_session(extensions) else {
        return CodeModeKind::TypeScript;
    };
    let Some(user) = extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<MacroUserIdStr<'static>>())
    else {
        return CodeModeKind::TypeScript;
    };
    code_mode.service.code_mode_kind(user, Some(session)).await
}

/// How often a waiting call tells its client it is still going.
const KEEP_ALIVE_EVERY: std::time::Duration = std::time::Duration::from_secs(15);

/// Await `call`, sending a progress notification under `token` every
/// [`KEEP_ALIVE_EVERY`] until it finishes, so a client that resets its
/// timeout on progress keeps waiting through an approval.
async fn keep_alive<T>(
    call: impl Future<Output = T>,
    token: Option<rmcp::model::ProgressToken>,
    peer: &rmcp::Peer<rmcp::RoleServer>,
) -> T {
    let Some(token) = token else {
        return call.await;
    };
    tokio::pin!(call);
    let mut ticks = tokio::time::interval_at(
        tokio::time::Instant::now() + KEEP_ALIVE_EVERY,
        KEEP_ALIVE_EVERY,
    );
    let mut progress = 0_u32;
    loop {
        tokio::select! {
            result = &mut call => return result,
            _ = ticks.tick() => {
                progress += 1;
                let notice = rmcp::model::ProgressNotificationParam::new(
                    token.clone(),
                    f64::from(progress),
                )
                .with_message("Waiting for approval or the program");
                if let Err(error) = peer.notify_progress(notice).await {
                    tracing::warn!(error = ?error, "could not send a keep-alive");
                }
            }
        }
    }
}
