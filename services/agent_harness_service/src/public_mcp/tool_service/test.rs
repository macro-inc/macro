use super::*;
use ai_toolset::AsyncToolCollection;
use bot_id::BotId;
use rmcp::{handler::server::ServerHandler, model::ErrorCode};

fn empty_service() -> AuthenticatedToolService<()> {
    AuthenticatedToolService::new(
        Arc::new(AsyncToolCollection::new()),
        (),
        "https://macro.com".to_owned(),
        url::Url::parse("https://static-file-service.macro.com").unwrap(),
        McpAnalytics::disabled(),
    )
}

#[tokio::test]
async fn server_info_advertises_macro_tools() {
    let info = empty_service().get_info();

    assert_eq!(info.server_info.name, "macro-tools");
    assert_eq!(info.server_info.title.as_deref(), Some("Macro"));
    assert_eq!(info.server_info.version, env!("CARGO_PKG_VERSION"));
    assert!(
        info.server_info
            .description
            .as_deref()
            .is_some_and(|description| description.contains("documents, emails, and messages"))
    );
    assert!(info.capabilities.tools.is_some());
}

#[tokio::test]
async fn server_info_advertises_the_web_app_favicon() {
    let info = empty_service().get_info();

    let icons = info
        .server_info
        .icons
        .expect("server should advertise an icon");
    let [icon] = icons.as_slice() else {
        panic!("server should advertise exactly one icon");
    };

    // The same file the web app's <link rel="icon"> points at.
    assert_eq!(icon.src, "https://macro.com/app/macro-favicon.svg");
    assert_eq!(icon.mime_type.as_deref(), Some("image/svg+xml"));
    assert_eq!(icon.sizes.as_deref(), Some(["any".to_owned()].as_slice()));
}

#[tokio::test]
async fn server_instructions_describe_available_workflows() {
    let instructions = empty_service()
        .get_info()
        .instructions
        .expect("server should provide MCP instructions");

    for expected_text in [
        "Macro workspace",
        "ContentSearch",
        "NameSearch",
        "ReadContent",
        "ReadMetadata",
        "ReadAgentSession",
        "ReadChannelMessages",
        "ReadChannelThread",
        "ReadChannelMessageContext",
        "downloadable URLs",
        "CreateDocument",
        "ListEntities",
        "ListSkills",
        "ReadSkill",
    ] {
        assert!(
            instructions.contains(expected_text),
            "instructions should mention {expected_text}"
        );
    }
}

#[tokio::test]
async fn server_instructions_link_items_as_urls_not_mention_tags() {
    let instructions = empty_service()
        .get_info()
        .instructions
        .expect("server should provide MCP instructions");

    // MCP responses must link items with plain URLs built from the app base URL.
    assert!(
        instructions.contains("https://macro.com/app/"),
        "instructions should build item links from the app base url"
    );
    // And must steer the model away from the in-app mention markup.
    assert!(
        instructions.contains("<m-document-mention>"),
        "instructions should reference the mention tag it is forbidding"
    );
    assert!(
        instructions.contains("Do NOT emit"),
        "instructions should forbid emitting mention tags in MCP responses"
    );
    // Lists of items should be rendered as a table with number/name/link columns.
    for column in ["number", "name", "link"] {
        assert!(
            instructions.contains(column),
            "instructions should describe the {column} table column"
        );
    }
}

#[tokio::test]
async fn empty_toolset_lists_no_tools() {
    assert!(empty_service().tool_definitions().is_empty());
}

/// Anthropic's connector directory rejects any tool missing a display title or
/// the applicable `readOnlyHint`/`destructiveHint`, and any tool name over 64
/// characters. Assert it against the toolset the server actually exposes, so a
/// newly added tool can't quietly regress the submission.
#[test]
fn tools_hidden_from_chatgpt_still_exist() {
    let tools = agent_tools::tools_for(agent_tools::AiHost::Mcp);
    for name in HIDDEN_FROM_CHATGPT {
        assert!(tools.toolset.tools.contains_key(name), "{name} was renamed");
    }
}

#[test]
fn every_exposed_tool_meets_directory_requirements() {
    let tools = agent_tools::tools_for(agent_tools::AiHost::Mcp);
    assert!(
        !tools.toolset.tools.is_empty(),
        "the MCP toolset should not be empty"
    );

    for (name, tool) in tools.toolset.tools.iter() {
        let annotations = mcp_annotations(&tool.annotations);

        assert!(
            name.len() <= 64,
            "{name} exceeds the 64-character tool name limit"
        );
        assert!(
            annotations
                .title
                .as_deref()
                .is_some_and(|title| !title.trim().is_empty()),
            "{name} has no display title"
        );
        assert!(
            annotations.read_only_hint.is_some(),
            "{name} has no readOnlyHint"
        );
        assert!(
            annotations.destructive_hint.is_some(),
            "{name} has no destructiveHint"
        );
        assert!(
            !(annotations.read_only_hint == Some(true)
                && annotations.destructive_hint == Some(true)),
            "{name} claims to be both read-only and destructive"
        );
    }
}

#[test]
fn read_only_tools_map_to_read_only_hint() {
    let annotations = mcp_annotations(&ai_toolset::ToolAnnotations::read_only("Read document"));

    assert_eq!(annotations.title.as_deref(), Some("Read document"));
    assert_eq!(annotations.read_only_hint, Some(true));
    assert_eq!(annotations.destructive_hint, Some(false));
    assert_eq!(annotations.idempotent_hint, Some(true));
    assert_eq!(annotations.open_world_hint, Some(false));
}

#[test]
fn destructive_tools_map_to_destructive_hint() {
    let annotations =
        mcp_annotations(&ai_toolset::ToolAnnotations::destructive("Send email").with_open_world());

    assert_eq!(annotations.title.as_deref(), Some("Send email"));
    assert_eq!(annotations.read_only_hint, Some(false));
    assert_eq!(annotations.destructive_hint, Some(true));
    assert_eq!(annotations.open_world_hint, Some(true));
}

#[test]
fn additive_tools_set_neither_hint() {
    let annotations = mcp_annotations(&ai_toolset::ToolAnnotations::additive("Create document"));

    assert_eq!(annotations.read_only_hint, Some(false));
    assert_eq!(annotations.destructive_hint, Some(false));
}

#[test]
fn authenticated_user_id_is_read_from_http_request_parts() {
    let expected_user_id = MacroUserIdStr::try_from_email("User@macro.com").unwrap();
    let mut parts = http::Request::new(()).into_parts().0;
    parts.extensions.insert(expected_user_id.clone());

    let mut extensions = rmcp::model::Extensions::new();
    extensions.insert(parts);

    let user_id = AuthenticatedToolService::<()>::authenticated_user_id(&extensions).unwrap();

    assert_eq!(user_id, expected_user_id);
}

#[test]
fn authenticated_user_id_requires_request_parts() {
    let error =
        AuthenticatedToolService::<()>::authenticated_user_id(&rmcp::model::Extensions::new())
            .expect_err("missing request parts should fail auth extraction");

    assert_eq!(error.code, ErrorCode::INTERNAL_ERROR);
    assert_eq!(error.message, "missing user identity — is auth configured?");
}

#[test]
fn authenticated_user_id_requires_user_extension_inside_request_parts() {
    let parts = http::Request::new(()).into_parts().0;
    let mut extensions = rmcp::model::Extensions::new();
    extensions.insert(parts);

    let error = AuthenticatedToolService::<()>::authenticated_user_id(&extensions)
        .expect_err("missing user id should fail auth extraction");

    assert_eq!(error.code, ErrorCode::INTERNAL_ERROR);
    assert_eq!(error.message, "missing user identity — is auth configured?");
}

fn call_extensions(
    caller: Option<ToolCaller>,
    headers: &[(&str, &str)],
) -> rmcp::model::Extensions {
    let mut request = http::Request::new(());
    for (name, value) in headers {
        request.headers_mut().insert(
            http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
            http::HeaderValue::from_str(value).unwrap(),
        );
    }
    let mut parts = request.into_parts().0;
    if let Some(caller) = caller {
        parts.extensions.insert(caller);
    }
    let mut extensions = rmcp::model::Extensions::new();
    extensions.insert(parts);
    extensions
}

/// The caller is whatever the bearer middleware authenticated; a bot the
/// request names for itself never replaces it.
#[test]
fn the_caller_is_the_authenticated_one_not_one_the_request_names() {
    let forged = BotId::TEST_A.to_string();

    assert_eq!(
        caller(&call_extensions(
            Some(ToolCaller::ApiKey),
            &[("x-macro-agent-id", &forged), ("x-macro-bot-id", &forged)],
        ))
        .unwrap(),
        ToolCaller::ApiKey
    );
}

/// With no authenticated caller there is nothing to write as, so the call
/// fails instead of falling back to the Macro bot.
#[test]
fn a_call_without_a_caller_is_refused() {
    let error = caller(&call_extensions(None, &[])).expect_err("no caller");

    assert_eq!(error.code, ErrorCode::INTERNAL_ERROR);
}

mod code_mode {
    use super::*;
    use agent_code_mode_core::ExecutionId;
    use agent_code_mode_core::Program;
    use agent_code_mode_core::ProgramRequest;
    use ai_toolset::{ToolAnnotated, ToolAnnotations};
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use rmcp::model::ProtocolVersion;
    use rmcp::transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    };
    use serde::Deserialize;
    use std::collections::BTreeSet;
    use std::sync::Mutex;
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt;
    use {
        agent_code_mode_core::CodeModeError, agent_code_mode_core::ExecutionStatus,
        agent_code_mode_core::UserCodeMode, agent_code_mode_core::UserExecutionReceipt,
    };

    const USER: &str = "user@example.com";

    /// Records who ran what, as which agent, and returns the source length as data.
    #[derive(Default)]
    struct Runs(
        Mutex<Vec<(String, String)>>,
        Mutex<Vec<ToolCaller>>,
        Mutex<Vec<Option<uuid::Uuid>>>,
    );
    #[async_trait::async_trait]
    impl UserCodeMode for Runs {
        async fn execute(
            &self,
            user: &MacroUserIdStr<'static>,
            caller: &ToolCaller,
            session: Option<uuid::Uuid>,
            request: ProgramRequest,
            _: CancellationToken,
        ) -> Result<UserExecutionReceipt, CodeModeError> {
            let Program::Source(source) = request.program else {
                return Err(CodeModeError::Invalid("this fake runs only sources".into()));
            };
            self.1.lock().unwrap().push(caller.clone());
            self.2.lock().unwrap().push(session);
            self.0
                .lock()
                .unwrap()
                .push((user.to_string(), source.clone()));
            Ok(UserExecutionReceipt {
                execution_id: ExecutionId::mint(),
                status: ExecutionStatus::Succeeded,
                activity: vec![],
                activity_truncated: false,
                result: Some(serde_json::json!({"data": source.len()})),
                error: None,
            })
        }
    }

    /// Direct tools that used to leak next to code mode on `tools/list`.
    #[derive(Deserialize, schemars::JsonSchema)]
    #[schemars(title = "NameSearch", description = "Search by name.")]
    struct NameSearch {}
    impl ToolAnnotated for NameSearch {
        const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Search by name");
    }
    #[async_trait::async_trait]
    impl ai_toolset::AsyncTool<()> for NameSearch {
        type Output = serde_json::Value;
        async fn call(
            &self,
            _: ai_toolset::ServiceContext<()>,
            _: ai_toolset::RequestContext,
        ) -> ai_toolset::ToolResult<Self::Output> {
            Ok(serde_json::json!({"ok": true}))
        }
    }

    #[derive(Deserialize, schemars::JsonSchema)]
    #[schemars(title = "ReadContent", description = "Read a document.")]
    struct ReadContent {}
    impl ToolAnnotated for ReadContent {
        const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Read document");
    }
    #[async_trait::async_trait]
    impl ai_toolset::AsyncTool<()> for ReadContent {
        type Output = serde_json::Value;
        async fn call(
            &self,
            _: ai_toolset::ServiceContext<()>,
            _: ai_toolset::RequestContext,
        ) -> ai_toolset::ToolResult<Self::Output> {
            Ok(serde_json::json!({"ok": true}))
        }
    }

    #[derive(Deserialize, schemars::JsonSchema)]
    #[schemars(title = "EditDocument", description = "Edit a document.")]
    struct EditDocument {}
    impl ToolAnnotated for EditDocument {
        const ANNOTATIONS: ToolAnnotations = ToolAnnotations::destructive("Edit document");
    }
    #[async_trait::async_trait]
    impl ai_toolset::AsyncTool<()> for EditDocument {
        type Output = serde_json::Value;
        async fn call(
            &self,
            _: ai_toolset::ServiceContext<()>,
            _: ai_toolset::RequestContext,
        ) -> ai_toolset::ToolResult<Self::Output> {
            Ok(serde_json::json!({"ok": true}))
        }
    }

    #[derive(Deserialize, schemars::JsonSchema)]
    #[schemars(title = "ListCalendarEvents", description = "List calendar events.")]
    struct ListCalendarEvents {}
    impl ToolAnnotated for ListCalendarEvents {
        const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("List calendar events");
    }
    #[async_trait::async_trait]
    impl ai_toolset::AsyncTool<()> for ListCalendarEvents {
        type Output = serde_json::Value;
        async fn call(
            &self,
            _: ai_toolset::ServiceContext<()>,
            _: ai_toolset::RequestContext,
        ) -> ai_toolset::ToolResult<Self::Output> {
            Ok(serde_json::json!({"ok": true}))
        }
    }

    #[derive(Deserialize, schemars::JsonSchema)]
    #[schemars(title = "ManageAgentSession", description = "Manage a session.")]
    struct ManageAgentSession {}
    impl ToolAnnotated for ManageAgentSession {
        const ANNOTATIONS: ToolAnnotations = ToolAnnotations::destructive("Manage a session");
    }
    #[async_trait::async_trait]
    impl ai_toolset::AsyncTool<()> for ManageAgentSession {
        type Output = serde_json::Value;
        async fn call(
            &self,
            _: ai_toolset::ServiceContext<()>,
            _: ai_toolset::RequestContext,
        ) -> ai_toolset::ToolResult<Self::Output> {
            Ok(serde_json::json!({"ok": true}))
        }
    }

    const DIRECT_TOOLS: [&str; 5] = [
        "EditDocument",
        "ListCalendarEvents",
        "ManageAgentSession",
        "NameSearch",
        "ReadContent",
    ];
    const CHATGPT_TOOLS: [&str; 4] = [
        "EditDocument",
        "ListCalendarEvents",
        "NameSearch",
        "ReadContent",
    ];

    fn catalog() -> Arc<AsyncToolCollection<()>> {
        Arc::new(
            AsyncToolCollection::new()
                .add_tool::<NameSearch, ()>()
                .add_tool::<ReadContent, ()>()
                .add_tool::<EditDocument, ()>()
                .add_tool::<ListCalendarEvents, ()>()
                .add_tool::<ManageAgentSession, ()>(),
        )
    }

    fn catalog_service() -> AuthenticatedToolService<()> {
        AuthenticatedToolService::new(
            catalog(),
            (),
            "https://macro.com".to_owned(),
            url::Url::parse("https://static-file-service.macro.com").unwrap(),
            McpAnalytics::disabled(),
        )
    }

    fn app(runs: Arc<dyn UserCodeMode>) -> axum::Router {
        let surface = Arc::new(CodeModeSurface {
            tools: Arc::new(agent_code_mode_inbound::toolset::user_toolset()),
            service: runs,
            cognition: None,
        });
        let mut config =
            StreamableHttpServerConfig::default().with_allowed_hosts(["localhost".to_owned()]);
        config.legacy_session_mode = false;
        config.json_response = true;
        let service = StreamableHttpService::new(
            move || Ok(catalog_service().with_code_mode(surface.clone())),
            Arc::new(LocalSessionManager::default()),
            config,
        );
        // Stands in for the bearer middleware's user id; each request carries
        // its caller as the middleware would leave it.
        axum::Router::new()
            .nest_service("/mcp", service)
            .layer(axum::middleware::from_fn(
                |mut request: axum::extract::Request, next: axum::middleware::Next| async move {
                    let user = request.headers()["x-user"].to_str().unwrap().to_owned();
                    request
                        .extensions_mut()
                        .insert(MacroUserIdStr::try_from_email(&user).unwrap());
                    next.run(request).await
                },
            ))
    }

    async fn rpc(
        app: axum::Router,
        user: &str,
        method: &str,
        params: serde_json::Value,
    ) -> serde_json::Value {
        rpc_as(app, user, Some(ToolCaller::ApiKey), method, params).await
    }

    /// An RPC the bearer middleware authenticated as `caller`.
    async fn rpc_as(
        app: axum::Router,
        user: &str,
        caller: Option<ToolCaller>,
        method: &str,
        params: serde_json::Value,
    ) -> serde_json::Value {
        rpc_with(app, user, caller, method, params, &[]).await
    }

    /// [`rpc_as`], declaring `protocol_version` in `mcp-protocol-version`.
    async fn rpc_versioned(
        app: axum::Router,
        user: &str,
        caller: Option<ToolCaller>,
        method: &str,
        params: serde_json::Value,
        protocol_version: Option<String>,
    ) -> serde_json::Value {
        match protocol_version {
            Some(version) => {
                rpc_with(
                    app,
                    user,
                    caller,
                    method,
                    params,
                    &[("mcp-protocol-version", &version), ("mcp-method", method)],
                )
                .await
            }
            None => rpc_with(app, user, caller, method, params, &[]).await,
        }
    }

    /// An RPC as `caller` with extra headers.
    async fn rpc_with(
        app: axum::Router,
        user: &str,
        caller: Option<ToolCaller>,
        method: &str,
        params: serde_json::Value,
        headers: &[(&str, &str)],
    ) -> serde_json::Value {
        let mut request = Request::builder();
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(caller) = caller {
            request = request.extension(caller);
        }
        let response = app
            .oneshot(
                request
                    .method("POST")
                    .uri("/mcp")
                    .header("host", "localhost")
                    .header("x-user", user)
                    .header("content-type", "application/json")
                    .header("accept", "application/json, text/event-stream")
                    .body(Body::from(
                        serde_json::json!({
                            "jsonrpc": "2.0", "id": 1, "method": method, "params": params,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn mcp_client(name: &str) -> Option<ToolCaller> {
        Some(ToolCaller::McpClient {
            name: Some(name.to_owned()),
        })
    }

    #[tokio::test]
    async fn chatgpt_lists_standard_tools() {
        let app = app(Arc::new(Runs::default()));
        let listed = rpc_as(
            app.clone(),
            USER,
            mcp_client("ChatGPT"),
            "tools/list",
            serde_json::json!({}),
        )
        .await;
        assert_eq!(tool_names(&listed), CHATGPT_TOOLS);

        let nameless = rpc_as(
            app.clone(),
            USER,
            Some(ToolCaller::McpClient { name: None }),
            "tools/list",
            serde_json::json!({}),
        )
        .await;
        assert_eq!(tool_names(&nameless), CHATGPT_TOOLS);

        let other = rpc_as(
            app,
            USER,
            mcp_client("Claude"),
            "tools/list",
            serde_json::json!({}),
        )
        .await;
        assert!(tool_names(&other).contains(&"ExecuteCode".to_owned()));
    }

    #[tokio::test]
    async fn chatgpt_cannot_call_a_hidden_tool() {
        let response = rpc_as(
            app(Arc::new(Runs::default())),
            USER,
            mcp_client("ChatGPT"),
            "tools/call",
            serde_json::json!({"name": "ManageAgentSession", "arguments": {}}),
        )
        .await;
        assert!(
            response["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains("not found")),
            "{response}"
        );
    }

    #[tokio::test]
    async fn chatgpt_calls_native_tools_directly() {
        for caller in [
            mcp_client("ChatGPT"),
            Some(ToolCaller::McpClient { name: None }),
        ] {
            let response = rpc_as(
                app(Arc::new(Runs::default())),
                USER,
                caller,
                "tools/call",
                serde_json::json!({"name": "NameSearch", "arguments": {}}),
            )
            .await;
            assert_eq!(
                response["result"]["structuredContent"],
                serde_json::json!({"ok": true}),
                "{response}"
            );
        }
    }

    #[tokio::test]
    async fn chatgpt_cannot_run_code() {
        let runs = Arc::new(Runs::default());
        let response = rpc_as(
            app(runs.clone()),
            USER,
            mcp_client("ChatGPT"),
            "tools/call",
            serde_json::json!({"name": "ExecuteCode", "arguments": {"source": "1"}}),
        )
        .await;
        assert!(
            response["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains("not found")),
            "{response}"
        );
        assert!(runs.0.lock().unwrap().is_empty());
    }

    fn tool_names(response: &serde_json::Value) -> Vec<String> {
        let mut names: Vec<String> = response["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect();
        names.sort();
        names
    }

    /// The handshake a client opens `version` with, as (method, params,
    /// `mcp-protocol-version` header).
    fn handshake(version: &ProtocolVersion) -> (&'static str, serde_json::Value, Option<String>) {
        let client_info = serde_json::json!({"name": "test", "version": "1"});
        if version.has_initialize() {
            return (
                "initialize",
                serde_json::json!({
                    "protocolVersion": version,
                    "capabilities": {},
                    "clientInfo": client_info,
                }),
                None,
            );
        }
        assert_eq!(
            version,
            &ProtocolVersion::V_2026_07_28,
            "protocol {version} is supported but this test doesn't know its handshake: add it, \
             and make the server answer it with `instructions` for the caller's mode"
        );
        (
            "server/discover",
            serde_json::json!({"_meta": {
                "io.modelcontextprotocol/protocolVersion": version,
                "io.modelcontextprotocol/clientInfo": client_info,
                "io.modelcontextprotocol/clientCapabilities": {},
            }}),
            Some(version.to_string()),
        )
    }

    /// The tool names `instructions` mentions, out of every tool the server
    /// has in any mode.
    fn named_tools(instructions: &str) -> BTreeSet<String> {
        let words: BTreeSet<&str> = instructions
            .split(|c: char| !c.is_ascii_alphanumeric())
            .collect();
        agent_tools::tools_for(agent_tools::AiHost::Mcp)
            .toolset
            .tools
            .keys()
            .chain(
                agent_code_mode_inbound::toolset::user_toolset()
                    .tools
                    .keys(),
            )
            .filter(|name| words.contains(name.as_str()))
            .cloned()
            .collect()
    }

    /// Every handshake at every protocol version the server supports, for
    /// every kind of caller, describes the tools that caller is listed, and
    /// no others. A handshake that falls back to rmcp's default (`get_info`)
    /// describes the direct tools to a code-mode client, which then calls
    /// tools it doesn't have.
    ///
    /// Checked on the surface paragraph, before the shared guidance
    /// (`mcp_instructions`) every mode appends: that guidance is written for
    /// both modes and names a direct tool beside its SDK form.
    #[tokio::test]
    async fn every_handshake_describes_the_listed_tools() {
        let app = app(Arc::new(Runs::default()));
        let service = catalog_service();
        let versions = service.supported_protocol_versions();
        assert!(
            versions.iter().any(|version| !version.has_initialize()),
            "the discover handshake must stay covered"
        );
        // What production lists in standard mode (`list_tools`' ChatGPT
        // filter): the HTTP test catalog only stands in for it, so a new
        // filter there must be mirrored here.
        let direct_tools: BTreeSet<String> = agent_tools::tools_for(agent_tools::AiHost::Mcp)
            .toolset
            .tools
            .keys()
            .filter(|name| !HIDDEN_FROM_CHATGPT.contains(&name.as_str()))
            .cloned()
            .collect();
        let callers = [
            ("api key", Some(ToolCaller::ApiKey)),
            ("agent", Some(ToolCaller::Agent(BotId::TEST_A))),
            ("mcp client", mcp_client("Claude Code")),
            ("chatgpt", mcp_client("ChatGPT")),
            (
                "nameless client",
                Some(ToolCaller::McpClient { name: None }),
            ),
        ];
        for (label, caller) in callers {
            let listed = rpc_as(
                app.clone(),
                USER,
                caller.clone(),
                "tools/list",
                serde_json::json!({}),
            )
            .await;
            let listed: BTreeSet<String> = tool_names(&listed).into_iter().collect();
            let code_mode = listed.contains("ExecuteCode");
            for version in versions.iter() {
                let (method, params, header) = handshake(version);
                let response =
                    rpc_versioned(app.clone(), USER, caller.clone(), method, params, header).await;
                let instructions = response["result"]["instructions"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{label} {method} {version}: {response}"));
                let surface = instructions
                    .strip_suffix(&mcp_instructions("https://macro.com"))
                    .unwrap_or_else(|| {
                        panic!("{label} {method} {version}: shared guidance missing")
                    });
                let named = named_tools(surface);
                if code_mode {
                    assert_eq!(
                        named, listed,
                        "{label} {method} {version}: instructions name other tools than it lists"
                    );
                } else {
                    let unlisted: Vec<_> = named.difference(&direct_tools).collect();
                    assert!(
                        unlisted.is_empty(),
                        "{label} {method} {version}: instructions name unlisted tools {unlisted:?}"
                    );
                    assert!(
                        named.contains("ReadContent"),
                        "{label} {method} {version}: direct-tool instructions expected"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn every_client_but_chatgpt_sees_code_mode_tools_and_instructions() {
        let app = app(Arc::new(Runs::default()));

        let listed = rpc(app.clone(), USER, "tools/list", serde_json::json!({})).await;
        assert_eq!(
            tool_names(&listed),
            ["DescribeCodeTools", "ExecuteCode", "ReadCodeDocs"]
        );
        for leaked in DIRECT_TOOLS {
            assert!(
                !tool_names(&listed).iter().any(|name| name == leaked),
                "{leaked} must not appear on the code-mode catalog"
            );
        }

        let initialize = serde_json::json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"},
        });
        let listed = rpc(app.clone(), USER, "initialize", initialize.clone()).await;
        let code_mode_instructions = listed["result"]["instructions"].as_str().unwrap();
        assert!(code_mode_instructions.contains("Code mode is on"));
        assert!(code_mode_instructions.contains("ExecuteCode"));
        assert!(code_mode_instructions.contains("DescribeCodeTools"));
        assert!(code_mode_instructions.contains("Never guess an SDK method"));
        for leaked in [
            "NameSearch",
            "ReadContent",
            "ContentSearch",
            "Direct tools remain",
        ] {
            assert!(
                !code_mode_instructions.contains(leaked),
                "code-mode initialize must not advertise {leaked}"
            );
        }
        let chatgpt = rpc_as(app, USER, mcp_client("ChatGPT"), "initialize", initialize).await;
        let chatgpt_instructions = chatgpt["result"]["instructions"].as_str().unwrap();
        assert!(!chatgpt_instructions.contains("Code mode is on"));
        assert!(chatgpt_instructions.contains("ContentSearch"));
        assert!(chatgpt_instructions.contains("NameSearch"));
    }

    #[tokio::test]
    async fn execute_code_runs_as_the_caller() {
        let runs = Arc::new(Runs::default());
        let app = app(runs.clone());
        let call = serde_json::json!({
            "name": "ExecuteCode",
            "arguments": {"source": "export async function main() { return {data: 1}; }"},
        });

        let listed = rpc(app.clone(), USER, "tools/call", call).await;
        assert_eq!(listed["result"]["structuredContent"]["status"], "succeeded");
        assert_eq!(
            *runs.0.lock().unwrap(),
            [(
                format!("macro|{USER}"),
                "export async function main() { return {data: 1}; }".to_owned()
            )]
        );
    }

    /// Every public tool call, in either mode, has a span tying it to its
    /// caller by opaque ids alone: the FusionAuth id, the OAuth client's id
    /// and registered name. The Macro user id, an email, is never on it.
    #[tokio::test]
    async fn a_tool_call_span_names_its_caller_by_opaque_ids() {
        use opentelemetry::{Key, Value};

        let spans = crate::test_spans::exported_spans();
        let app = app(Arc::new(Runs::default()));
        for (client_id, client_name, tool) in [
            ("client-code-mode", "Hermes", "ExecuteCode"),
            ("client-standard-mode", "ChatGPT", "NameSearch"),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .extension(ToolCaller::McpClient {
                            name: Some(client_name.to_owned()),
                        })
                        .extension(mcp_auth_proxy::inbound::middleware::McpCallerIds {
                            fusionauth_user_id: Some("fusion-user-1".to_owned()),
                            oauth_client_id: Some(client_id.to_owned()),
                        })
                        .method("POST")
                        .uri("/mcp")
                        .header("host", "localhost")
                        .header("x-user", USER)
                        .header("content-type", "application/json")
                        .header("accept", "application/json, text/event-stream")
                        .body(Body::from(
                            serde_json::json!({
                                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                                "params": {"name": tool, "arguments": {"source": "1"}},
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert!(response.status().is_success());
        }

        spans.provider.force_flush().unwrap();
        let finished = spans.exporter.get_finished_spans().unwrap();
        for (client_id, client_name, tool, mode) in [
            ("client-code-mode", "Hermes", "ExecuteCode", "code"),
            ("client-standard-mode", "ChatGPT", "NameSearch", "standard"),
        ] {
            let span = finished
                .iter()
                .find(|span| {
                    span.name == "public_mcp.call_tool"
                        && span.attributes.iter().any(|attribute| {
                            attribute.key == Key::from_static_str("mcp.client.id")
                                && attribute.value == Value::from(client_id)
                        })
                })
                .unwrap_or_else(|| panic!("no tool call span for {client_id}"));
            let attributes: std::collections::BTreeMap<String, String> = span
                .attributes
                .iter()
                .map(|attribute| (attribute.key.to_string(), attribute.value.to_string()))
                .collect();
            for (key, value) in [
                ("mcp.tool.name", tool),
                ("mcp.tool_mode", mode),
                ("mcp.caller", "oauth_client"),
                ("mcp.client.name", client_name),
                ("fusionauth_user_id", "fusion-user-1"),
                ("mcp.outcome", "success"),
            ] {
                assert_eq!(
                    attributes.get(key).map(String::as_str),
                    Some(value),
                    "{key}: {attributes:?}"
                );
            }
            assert!(
                attributes.values().all(|value| !value.contains(USER)),
                "{attributes:?}"
            );
        }
    }

    /// `ExecuteCode` runs for exactly the caller the middleware
    /// authenticated, one per kind, so its credential can be minted for it.
    #[tokio::test]
    async fn execute_code_runs_for_each_kind_of_caller() {
        let runs = Arc::new(Runs::default());
        let app = app(runs.clone());
        let call = serde_json::json!({
            "name": "ExecuteCode",
            "arguments": {"source": "export async function main() { return {data: 1}; }"},
        });
        let callers = [
            ToolCaller::Agent(BotId::TEST_A),
            ToolCaller::McpClient {
                name: Some("Claude Code".to_owned()),
            },
            ToolCaller::ApiKey,
        ];

        for caller in callers.clone() {
            rpc_as(app.clone(), USER, Some(caller), "tools/call", call.clone()).await;
        }

        assert_eq!(*runs.1.lock().unwrap(), callers);
    }

    #[tokio::test]
    async fn managed_mcp_provenance_reaches_code_mode_but_external_callers_have_none() {
        let runs = Arc::new(Runs::default());
        let session = uuid::Uuid::now_v7();
        let external = app(runs.clone());
        let managed = external.clone().layer(axum::Extension(
            mcp_auth_proxy::inbound::middleware::ManagedAgentSession(session),
        ));
        let call = serde_json::json!({"name": "ExecuteCode", "arguments": {"source": "export async function main() { return {data: 1}; }"}});
        rpc_as(
            managed,
            USER,
            Some(ToolCaller::Agent(BotId::TEST_A)),
            "tools/call",
            call.clone(),
        )
        .await;
        rpc_as(external, USER, Some(ToolCaller::ApiKey), "tools/call", call).await;
        assert_eq!(*runs.2.lock().unwrap(), [Some(session), None]);
    }

    /// A request the middleware left without a caller runs nothing.
    #[tokio::test]
    async fn execute_code_without_a_caller_runs_nothing() {
        let runs = Arc::new(Runs::default());
        let app = app(runs.clone());
        let call = serde_json::json!({
            "name": "ExecuteCode",
            "arguments": {"source": "export async function main() { return {data: 1}; }"},
        });

        let response = rpc_as(app, USER, None, "tools/call", call).await;

        assert!(response.get("error").is_some());
        assert!(runs.1.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn unlisted_native_tools_are_refused_in_code_mode() {
        for (caller, name) in [
            (Some(ToolCaller::ApiKey), "NameSearch"),
            (mcp_client("Claude"), "NameSearch"),
            (mcp_client("Claude"), "ManageAgentSession"),
            (mcp_client("Claude"), "NoSuchTool"),
            (Some(ToolCaller::Agent(BotId::TEST_A)), "NameSearch"),
        ] {
            let response = rpc_as(
                app(Arc::new(Runs::default())),
                USER,
                caller,
                "tools/call",
                serde_json::json!({"name": name, "arguments": {}}),
            )
            .await;
            assert!(
                response["error"]["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("not available in code mode")),
                "{name}: {response}"
            );
        }
    }

    #[tokio::test]
    async fn native_tools_are_callable_without_a_code_runner() {
        let service = StreamableHttpService::new(
            || Ok(catalog_service()),
            Arc::new(LocalSessionManager::default()),
            {
                let mut config = StreamableHttpServerConfig::default()
                    .with_allowed_hosts(["localhost".to_owned()]);
                config.legacy_session_mode = false;
                config.json_response = true;
                config
            },
        );
        let app =
            axum::Router::new()
                .nest_service("/mcp", service)
                .layer(axum::middleware::from_fn(
                    |mut request: axum::extract::Request, next: axum::middleware::Next| async move {
                        request
                            .extensions_mut()
                            .insert(MacroUserIdStr::try_from_email(USER).unwrap());
                        next.run(request).await
                    },
                ));
        let response = rpc_as(
            app,
            USER,
            mcp_client("Claude"),
            "tools/call",
            serde_json::json!({"name": "NameSearch", "arguments": {}}),
        )
        .await;
        assert_eq!(
            response["result"]["structuredContent"],
            serde_json::json!({"ok": true}),
            "{response}"
        );
    }

    #[test]
    fn code_mode_tools_meet_directory_requirements() {
        for (name, tool) in agent_code_mode_inbound::toolset::user_toolset()
            .tools
            .iter()
        {
            let annotations = mcp_annotations(&tool.annotations);
            assert!(annotations.title.is_some(), "{name} has no display title");
            assert!(annotations.read_only_hint.is_some(), "{name}");
            assert!(annotations.destructive_hint.is_some(), "{name}");
        }
    }

    struct NoCredentials;
    #[async_trait::async_trait]
    impl agent_code_mode_core::UserExecutionCredentials for NoCredentials {
        async fn issue(
            &self,
            _: &MacroUserIdStr<'static>,
            _: &ToolCaller,
            _: Option<uuid::Uuid>,
        ) -> Result<code_execution_core::RunEnvironment, CodeModeError> {
            Ok(code_execution_core::RunEnvironment::default())
        }
    }

    /// Modules kept in memory, by user and execution.
    #[derive(Default)]
    struct Programs(Mutex<Vec<(String, ExecutionId, String)>>);
    #[async_trait::async_trait]
    impl agent_code_mode_core::UserPrograms for Programs {
        async fn save(
            &self,
            user: &MacroUserIdStr<'static>,
            execution: ExecutionId,
            module: &str,
        ) -> Result<(), CodeModeError> {
            self.0
                .lock()
                .unwrap()
                .push((user.to_string(), execution, module.to_owned()));
            Ok(())
        }
        async fn get(
            &self,
            user: &MacroUserIdStr<'static>,
            execution: ExecutionId,
        ) -> Result<Option<String>, CodeModeError> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .iter()
                .find(|(owner, id, _)| owner == user.as_ref() && *id == execution)
                .map(|(_, _, module)| module.clone()))
        }
    }

    #[tokio::test]
    #[ignore = "requires pinned Deno runtime"]
    async fn a_user_runs_a_checked_program_over_mcp() {
        let scratch = tempfile::tempdir().unwrap();
        let path = tokio::process::Command::new("which")
            .arg("deno")
            .output()
            .await
            .unwrap();
        assert!(path.status.success(), "Deno 2.9.6 must be on PATH");
        let binary: std::path::PathBuf = String::from_utf8(path.stdout).unwrap().trim().into();
        let deno = code_execution_outbound::deno::DenoRunner::new(
            binary.clone(),
            scratch.path().join("runs"),
            128,
        )
        .await
        .unwrap();
        let checker = code_execution_outbound::deno::check::DenoChecker::new(
            binary,
            scratch.path().join("checks"),
            1,
            4,
            64 * 1024,
        )
        .await
        .unwrap();
        let runner = code_execution_core::ExecutionService::new(
            Arc::new(deno),
            Arc::new(checker),
            code_execution_core::Limits::default(),
        )
        .unwrap();
        let app = app(Arc::new(agent_code_mode_core::UserCodeModeService::new(
            Arc::new(runner),
            Arc::new(NoCredentials),
            Arc::new(Programs::default()),
        )));

        let succeeded = rpc(
            app.clone(),
            USER,
            "tools/call",
            serde_json::json!({
                "name": "ExecuteCode",
                "arguments": {"source": "export async function main({macro}: CodeContext) { return {data: {sdk: typeof macro.documents, sum: [1, 2, 3].reduce((a, b) => a + b)}}; }"},
            }),
        )
        .await;
        let receipt = &succeeded["result"]["structuredContent"];
        assert_eq!(receipt["status"], "succeeded", "{succeeded}");
        assert_eq!(
            receipt["result"],
            serde_json::json!({"data": {"sdk": "object", "sum": 6}})
        );

        let failed = rpc(
            app.clone(),
            USER,
            "tools/call",
            serde_json::json!({
                "name": "ExecuteCode",
                "arguments": {"source": "export async function main({macro}: CodeContext) { return {data: await macro.noSuchEntity.list()}; }"},
            }),
        )
        .await;
        let receipt = &failed["result"]["structuredContent"];
        assert_eq!(receipt["status"], "failed", "{failed}");
        // A public run has no session, and the SDK has no such entity.
        let error = receipt["error"].as_str().unwrap();
        assert!(error.contains("doesn't type-check"), "{failed}");
        assert!(
            error.contains("Property 'noSuchEntity' does not exist on type 'Macro"),
            "{failed}"
        );
        assert!(error.contains("at main.ts:1:"), "{failed}");

        // The fix sends only the changed text against the failed run's id.
        let revised = rpc(
            app,
            USER,
            "tools/call",
            serde_json::json!({
                "name": "ExecuteCode",
                "arguments": {"revise": {
                    "execution_id": receipt["executionId"],
                    "edits": [{"old_text": "macro.noSuchEntity.list()", "new_text": "Promise.resolve(7)"}],
                }},
            }),
        )
        .await;
        let receipt = &revised["result"]["structuredContent"];
        assert_eq!(receipt["status"], "succeeded", "{revised}");
        assert_eq!(receipt["result"], serde_json::json!({"data": 7}));
    }

    fn discover_params() -> serde_json::Value {
        serde_json::json!({"_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
        }})
    }

    fn events_app() -> axum::Router {
        events_app_with(crate::public_mcp::events::test::fake_events())
    }

    fn events_app_with(events: Arc<McpEvents>) -> axum::Router {
        let mut config =
            StreamableHttpServerConfig::default().with_allowed_hosts(["localhost".to_owned()]);
        config.legacy_session_mode = false;
        config.json_response = true;
        let service = StreamableHttpService::new(
            move || Ok(catalog_service().with_events(events.clone())),
            Arc::new(LocalSessionManager::default()),
            config,
        );
        axum::Router::new()
            .nest_service("/mcp", service)
            .layer(axum::middleware::from_fn(
                |mut request: axum::extract::Request, next: axum::middleware::Next| async move {
                    let user = request.headers()["x-user"].to_str().unwrap().to_owned();
                    request
                        .extensions_mut()
                        .insert(MacroUserIdStr::try_from_email(&user).unwrap());
                    next.run(request).await
                },
            ))
    }

    #[tokio::test]
    async fn every_client_but_chatgpt_is_offered_events() {
        let app = events_app();
        let initialize = serde_json::json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"},
        });
        for (caller, offered) in [
            (Some(ToolCaller::ApiKey), true),
            (mcp_client("Claude"), true),
            (mcp_client("ChatGPT"), false),
            (Some(ToolCaller::McpClient { name: None }), false),
        ] {
            let label = format!("{caller:?}");
            for (method, params, headers) in [
                ("initialize", initialize.clone(), &[][..]),
                (
                    "server/discover",
                    discover_params(),
                    &[
                        ("mcp-protocol-version", "2026-07-28"),
                        ("mcp-method", "server/discover"),
                    ][..],
                ),
            ] {
                let answer =
                    rpc_with(app.clone(), USER, caller.clone(), method, params, headers).await;
                // A refused handshake would also lack the extension.
                assert!(
                    answer["result"]["capabilities"].is_object(),
                    "{label} {method}: {answer}"
                );
                let extension = &answer["result"]["capabilities"]["extensions"]["io.modelcontextprotocol/events"];
                assert_eq!(extension.is_object(), offered, "{label} {method}: {answer}");
            }
            let listed = rpc_as(
                app.clone(),
                USER,
                caller.clone(),
                "events/list",
                serde_json::json!({}),
            )
            .await;
            if offered {
                assert_eq!(
                    listed["result"]["events"][0]["name"], "macro.events",
                    "{label}"
                );
            } else {
                assert_eq!(listed["error"]["code"], -32601, "{label}: {listed}");
            }
        }
    }

    /// Whether `initialize` and `server/discover` offer MCP Events, and
    /// whether `events/list` answers, for an API-key caller.
    async fn events_offered(app: &axum::Router) -> [bool; 3] {
        let initialize = serde_json::json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"},
        });
        let caller = Some(ToolCaller::ApiKey);
        let mut offered = [false; 3];
        for (slot, (method, params, headers)) in [
            ("initialize", initialize, &[][..]),
            (
                "server/discover",
                discover_params(),
                &[
                    ("mcp-protocol-version", "2026-07-28"),
                    ("mcp-method", "server/discover"),
                ][..],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let answer = rpc_with(app.clone(), USER, caller.clone(), method, params, headers).await;
            assert!(
                answer["result"]["capabilities"].is_object(),
                "{method}: {answer}"
            );
            offered[slot] =
                answer["result"]["capabilities"]["extensions"]["io.modelcontextprotocol/events"]
                    .is_object();
        }
        let listed = rpc_as(
            app.clone(),
            USER,
            caller,
            "events/list",
            serde_json::json!({}),
        )
        .await;
        offered[2] = listed["result"]["events"].is_array();
        if !offered[2] {
            assert_eq!(listed["error"]["code"], -32601, "{listed}");
        }
        offered
    }

    #[tokio::test]
    async fn events_follow_the_users_enable_mcp_events_flag_and_fail_closed() {
        use feature_flags_core::{FlagSnapshot, FlagValue, fake::FakeFeatureFlags};
        let flag = |on| {
            Ok(FlagSnapshot::new([(
                "enable-mcp-events".to_owned(),
                FlagValue::Boolean(on),
            )]))
        };
        for (label, result, local, offered) in [
            ("on", flag(true), false, true),
            ("off", flag(false), false, false),
            ("unset", Ok(FlagSnapshot::default()), false, false),
            ("loader error", Err("posthog down".to_owned()), false, false),
            // A local stack is on until PostHog sets the flag.
            ("local unset", Ok(FlagSnapshot::default()), true, true),
            ("local loader error", Err("no key".to_owned()), true, true),
            ("local off", flag(false), true, false),
        ] {
            let mut flags = FakeFeatureFlags::default();
            flags.set(MacroUserIdStr::try_from_email(USER).unwrap(), result);
            let rollout = crate::public_mcp::events::Rollout(
                webhook_outbound::FlaggedMcpEvents::new(flags).with_on_without_flag(local),
            );
            let app = events_app_with(crate::public_mcp::events::test::fake_events_with(Arc::new(
                rollout,
            )));
            assert_eq!(
                events_offered(&app).await,
                [offered; 3],
                "{label}: [initialize, server/discover, events/list]"
            );
        }
    }

    #[tokio::test]
    async fn every_events_method_is_refused_while_mcp_events_is_off() {
        let app = events_app_with(crate::public_mcp::events::test::fake_events_with(Arc::new(
            crate::public_mcp::events::FixedRollout(webhook_core::mcp::ports::McpEventsAccess::OFF),
        )));
        for method in [
            "events/list",
            "events/subscribe",
            "events/unsubscribe",
            "events/stream",
            "events/poll",
        ] {
            let answer = rpc_as(
                app.clone(),
                USER,
                Some(ToolCaller::ApiKey),
                method,
                serde_json::json!({"name": "message.posted"}),
            )
            .await;
            assert_eq!(answer["error"]["code"], -32601, "{method}: {answer}");
        }
    }

    #[tokio::test]
    async fn chatgpt_through_its_worker_is_offered_events_whatever_its_credential() {
        // A token refreshed without a resource reaches here as ChatGPT's own
        // OAuth client; the Worker's methods under ChatGPT's profile still
        // get it events.
        let app = events_app();
        for caller in [
            mcp_client("ChatGPT"),
            Some(ToolCaller::McpClient { name: None }),
            Some(ToolCaller::ApiKey),
        ] {
            let listed = rpc_with(
                app.clone(),
                USER,
                caller.clone(),
                "com.macro/chatgpt/events/list",
                serde_json::json!({}),
                &[],
            )
            .await;
            assert!(
                listed["result"]["events"]
                    .as_array()
                    .is_some_and(|events| !events.is_empty()),
                "{caller:?}: {listed}"
            );
        }
    }

    #[tokio::test]
    async fn chatgpts_profile_needs_enable_mcp_events_chatgpt_too() {
        use feature_flags_core::{FlagSnapshot, FlagValue, fake::FakeFeatureFlags};
        let flags = |events, chatgpt| {
            Ok(FlagSnapshot::new([
                ("enable-mcp-events".to_owned(), FlagValue::Boolean(events)),
                (
                    "enable-mcp-events-chatgpt".to_owned(),
                    FlagValue::Boolean(chatgpt),
                ),
            ]))
        };
        for (label, result, chatgpt_answers, mcp_answers) in [
            ("both on", flags(true, true), true, true),
            ("chatgpt off", flags(true, false), false, true),
            ("events off", flags(false, true), false, false),
            ("loader error", Err("posthog down".to_owned()), false, false),
        ] {
            let mut loaded = FakeFeatureFlags::default();
            loaded.set(MacroUserIdStr::try_from_email(USER).unwrap(), result);
            let app = events_app_with(crate::public_mcp::events::test::fake_events_with(Arc::new(
                crate::public_mcp::events::Rollout(webhook_outbound::FlaggedMcpEvents::new(loaded)),
            )));
            for method in [
                "com.macro/chatgpt/events/list",
                "com.macro/chatgpt/events/subscribe",
                "com.macro/chatgpt/events/unsubscribe",
            ] {
                let answer = rpc_with(
                    app.clone(),
                    USER,
                    mcp_client("ChatGPT"),
                    method,
                    serde_json::json!({}),
                    &[],
                )
                .await;
                // Refused as unknown before anything else reads the request.
                assert_eq!(
                    answer["error"]["code"] != -32601,
                    chatgpt_answers,
                    "{label} {method}: {answer}"
                );
            }
            // MCP's own profile follows `enable-mcp-events` alone.
            assert_eq!(
                events_offered(&app).await,
                [mcp_answers; 3],
                "{label}: [initialize, server/discover, events/list]"
            );
        }
    }

    #[tokio::test]
    async fn a_server_without_events_offers_none() {
        let app = app(Arc::new(Runs::default()));
        let discovered = rpc_with(
            app.clone(),
            USER,
            Some(ToolCaller::ApiKey),
            "server/discover",
            discover_params(),
            &[
                ("mcp-protocol-version", "2026-07-28"),
                ("mcp-method", "server/discover"),
            ],
        )
        .await;
        assert!(
            discovered["result"]["capabilities"].is_object(),
            "{discovered}"
        );
        assert!(
            discovered["result"]["capabilities"]
                .get("extensions")
                .is_none_or(|extensions| extensions
                    .get("io.modelcontextprotocol/events")
                    .is_none()),
            "{discovered}"
        );
        let listed = rpc(app, USER, "events/list", serde_json::json!({})).await;
        assert_eq!(listed["error"]["code"], -32601, "{listed}");
    }
}
