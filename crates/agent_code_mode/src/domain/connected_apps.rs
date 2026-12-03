//! A running execution's route to the session agent's connected apps.
//!
//! A program reaches the same apps and custom MCP servers the session's
//! agent was given, through the harness's credential-stamping egress: the
//! sandbox never sees a token. The program spends the one account its
//! execution was approved for, and only while that execution runs in the
//! turn it was started for.

use agent_session::domain::model::AgentSessionId;
use ai_toolset::actor::ToolActor;
use async_trait::async_trait;
use connectors::inbound::toolset::DiscoverConnectorsResponse;
use connectors::inbound::toolset::DiscoveryRequest;
use connectors::inbound::toolset::{ConnectMcpServer, ConnectMcpServerResponse};
use entity_access::domain::models::{EditAccessLevel, EntityAccessReceipt};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::Instrument as _;
use utoipa::ToSchema;

use super::execution_access::{
    Refusal, check_binding, credential_for_session, record_backend_error,
};
use super::{CodeModeError, ExecutionId, ExecutionStatus, ExecutionStore, ExecutionTurns};

#[cfg(test)]
mod test;

/// Which store a connected app comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConnectedAppKind {
    /// An app connected through Macro Connect or Pipedream, keyed by its slug.
    App,
    /// A custom MCP server the owner added by URL, keyed by a digest of the URL.
    Custom,
}

/// Names one connected app: the key is its slug or its URL digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedAppRef {
    /// Which store the app comes from.
    pub kind: ConnectedAppKind,
    /// The app's slug, or its custom server key.
    pub key: String,
}

/// A connected app the session's agent may use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedApp {
    /// Which store the app comes from.
    pub kind: ConnectedAppKind,
    /// The app's slug, or its custom server key.
    pub key: String,
    /// Display name, e.g. `Slack` or the owner's name for a custom server.
    pub name: String,
}

/// One tool a connected app serves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedTool {
    /// The tool's name on its server.
    pub name: String,
    /// What the server says the tool does.
    pub description: Option<String>,
    /// JSON Schema for the tool's arguments.
    #[schema(value_type = Object)]
    pub input_schema: serde_json::Value,
}

/// One tool found by a search across the agent's connected apps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedToolMatch {
    /// The app serving the tool.
    pub app: ConnectedApp,
    /// The tool.
    pub tool: ConnectedTool,
}

/// The best matches across the agent's connected apps, and the apps whose
/// tools could not be listed, which the search did not cover.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedToolSearch {
    /// At most [`MAX_TOOL_MATCHES`] tools, best first.
    pub matches: Vec<ConnectedToolMatch>,
    /// Apps whose tools could not be listed.
    pub unsearched: Vec<ConnectedApp>,
}

/// Most tools one search returns.
pub const MAX_TOOL_MATCHES: usize = 20;

/// How long a search waits for any one app to list its tools. A slow server
/// (some answer `tools/list` in over 10 s) would otherwise hold up the whole
/// search; it is reported unsearched, and `app.tools()` still reads it.
pub const TOOL_LISTING_DEADLINE: std::time::Duration = std::time::Duration::from_secs(5);

/// How long a listing the search stopped waiting for may keep running. A
/// server that never answers would otherwise hold one of its app's call slots
/// for as long as the transport's own timeout.
pub const LATE_TOOL_LISTING_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

/// Call one tool of a connected app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CallConnectedTool {
    /// The tool's name on its server.
    pub tool: String,
    /// The tool's arguments, matching its input schema.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub arguments: serde_json::Map<String, serde_json::Value>,
}

/// A connected tool's answer: MCP's `CallToolResult`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedToolResult {
    /// The tool failed, or could not run; `content` says why.
    pub is_error: bool,
    /// MCP content blocks, e.g. `{type: "text", text}`.
    #[schema(value_type = Vec<Object>)]
    pub content: Vec<serde_json::Value>,
    /// Structured output, for tools that declare an output schema.
    #[schema(value_type = Option<Object>)]
    pub structured_content: Option<serde_json::Value>,
}

/// The accounts a session's turn can act as.
#[derive(Clone, Debug)]
pub struct SessionAccounts {
    /// The session owner.
    pub owner: MacroUserIdStr<'static>,
    /// The person behind the running turn; `None` for a system turn.
    pub requester: Option<MacroUserIdStr<'static>>,
}

/// A running execution's admitted use: the account its calls spend.
#[derive(Clone, Debug)]
pub struct ConnectedAppUse {
    /// The execution's session.
    pub session: AgentSessionId,
    /// The account choice the execution was approved for.
    pub acting_as: ToolActor,
    /// That choice resolved against the current turn.
    pub user: MacroUserIdStr<'static>,
}

/// The session agent's connected apps, reached through the harness egress.
#[async_trait]
pub trait ConnectedAppTools: Send + Sync + 'static {
    /// The accounts the session's current turn can act as.
    async fn accounts(&self, session: AgentSessionId) -> Result<SessionAccounts, CodeModeError>;
    /// The apps the session's agent was given, without contacting any of them.
    async fn apps(&self, usage: &ConnectedAppUse) -> Result<Vec<ConnectedApp>, CodeModeError>;
    /// The tools `app` serves.
    async fn tools(
        &self,
        usage: &ConnectedAppUse,
        app: &ConnectedAppRef,
    ) -> Result<Vec<ConnectedTool>, CodeModeError>;
    /// Call one of `app`'s tools as the execution's account. In a turn
    /// somebody other than the owner prompted, a call spending the owner's
    /// access waits for the owner to approve it.
    async fn call(
        &self,
        usage: &ConnectedAppUse,
        app: &ConnectedAppRef,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError>;
    /// Search the connectable app catalog, or inspect one app's tools and
    /// connection status: what the `DiscoverConnectors` tool does.
    async fn discover(
        &self,
        usage: &ConnectedAppUse,
        request: DiscoveryRequest,
    ) -> Result<DiscoverConnectorsResponse, CodeModeError>;
    /// Add a custom MCP server to the account's connections: what the
    /// `ConnectMcpServer` tool does.
    async fn add_server(
        &self,
        usage: &ConnectedAppUse,
        server: ConnectMcpServer,
    ) -> Result<ConnectMcpServerResponse, CodeModeError>;
}

/// Admits a running execution's connected-app requests.
#[derive(Clone)]
pub struct ConnectedAppService {
    store: Arc<dyn ExecutionStore>,
    turns: Arc<dyn ExecutionTurns>,
    tools: Arc<dyn ConnectedAppTools>,
}

impl ConnectedAppService {
    /// Bind the execution records, shared turn state and the egress adapter.
    pub fn new(
        store: Arc<dyn ExecutionStore>,
        turns: Arc<dyn ExecutionTurns>,
        tools: Arc<dyn ConnectedAppTools>,
    ) -> Self {
        Self {
            store,
            turns,
            tools,
        }
    }

    /// Admit only a running execution of the session's current turn, so a
    /// finished program, a replayed one or another turn cannot spend it, and
    /// only a caller holding the account that execution was approved to act
    /// as. The verified correlation and session must match the credential
    /// recorded before this execution started; scoped credentials are never
    /// admitted, even when their scope name is unknown.
    #[tracing::instrument(skip_all, fields(code_execution_id = %execution, agent_session_id = tracing::field::Empty, refusal = tracing::field::Empty, error = tracing::field::Empty, otel.status_code = tracing::field::Empty))]
    async fn admit(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        caller: &MacroUserIdStr<'static>,
        execution: ExecutionId,
    ) -> Result<ConnectedAppUse, CodeModeError> {
        let session =
            super::reviews::session_id(access.entity().entity_type, &access.entity().entity_id)?;
        tracing::Span::current().record("agent_session_id", tracing::field::display(session));
        let correlation = credential_for_session(session)?;
        if access.acting_user_id() != Some(caller) {
            return Err(Refusal::WrongAccount.error());
        }
        let record = self
            .store
            .get(session, execution)
            .await
            .inspect_err(record_backend_error)?;
        check_binding(&record, correlation)?;
        let active = self
            .turns
            .active(session)
            .await
            .inspect_err(record_backend_error)?;
        let (Some(acting_as), Some(turn)) = (record.acting_as, record.turn_id) else {
            return Err(Refusal::NotRunning.error());
        };
        if record.status != ExecutionStatus::Running || active != Some(turn) {
            return Err(Refusal::NotRunning.error());
        }

        let accounts = self
            .tools
            .accounts(session)
            .await
            .inspect_err(record_backend_error)?;
        let user = acting_as
            .resolve(&accounts.owner, accounts.requester.as_ref())
            .map_err(|_| Refusal::WrongAccount.error())?;
        if user != caller {
            return Err(Refusal::WrongAccount.error());
        }
        Ok(ConnectedAppUse {
            session,
            acting_as,
            user: caller.clone(),
        })
    }

    /// The apps the session's agent was given.
    pub async fn apps(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        caller: &MacroUserIdStr<'static>,
        execution: ExecutionId,
    ) -> Result<Vec<ConnectedApp>, CodeModeError> {
        let usage = self.admit(access, caller, execution).await?;
        self.tools.apps(&usage).await
    }

    /// The tools one of those apps serves.
    pub async fn tools(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        caller: &MacroUserIdStr<'static>,
        execution: ExecutionId,
        app: ConnectedAppRef,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        let usage = self.admit(access, caller, execution).await?;
        self.tools.tools(&usage, &app).await
    }

    /// Call one of an app's tools.
    pub async fn call(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        caller: &MacroUserIdStr<'static>,
        execution: ExecutionId,
        app: ConnectedAppRef,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        let usage = self.admit(access, caller, execution).await?;
        self.tools.call(&usage, &app, call).await
    }

    /// Search or inspect connectable apps.
    pub async fn discover(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        caller: &MacroUserIdStr<'static>,
        execution: ExecutionId,
        request: DiscoveryRequest,
    ) -> Result<DiscoverConnectorsResponse, CodeModeError> {
        let usage = self.admit(access, caller, execution).await?;
        self.tools.discover(&usage, request).await
    }

    /// Add a custom MCP server to the account's connections.
    pub async fn add_server(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        caller: &MacroUserIdStr<'static>,
        execution: ExecutionId,
        server: ConnectMcpServer,
    ) -> Result<ConnectMcpServerResponse, CodeModeError> {
        let usage = self.admit(access, caller, execution).await?;
        self.tools.add_server(&usage, server).await
    }

    /// Find tools across every app the agent was given by keywords matched
    /// against tool names and descriptions, ranked the way `SearchTools`
    /// ranks: by how many terms match. An app whose tools cannot be listed,
    /// or not within [`TOOL_LISTING_DEADLINE`], is reported, not fatal.
    pub async fn search_tools(
        &self,
        access: &EntityAccessReceipt<EditAccessLevel>,
        caller: &MacroUserIdStr<'static>,
        execution: ExecutionId,
        query: &str,
    ) -> Result<ConnectedToolSearch, CodeModeError> {
        let usage = self.admit(access, caller, execution).await?;
        let apps = self.tools.apps(&usage).await?;
        let tools = Arc::clone(&self.tools);
        Ok(search_across(apps, query, move |reference| {
            let tools = Arc::clone(&tools);
            let usage = usage.clone();
            async move { tools.tools(&usage, &reference).await }
        })
        .await)
    }
}

/// Find tools across `apps` by keywords matched against tool names and
/// descriptions, ranked the way `SearchTools` ranks: by how many terms
/// match. `list` reads one app's tools; an app it cannot list, or not within
/// [`TOOL_LISTING_DEADLINE`], is reported unsearched, not fatal.
pub async fn search_across<List, Listing>(
    apps: Vec<ConnectedApp>,
    query: &str,
    list: List,
) -> ConnectedToolSearch
where
    List: Fn(ConnectedAppRef) -> Listing,
    Listing: Future<Output = Result<Vec<ConnectedTool>, CodeModeError>> + Send + 'static,
{
    let listings = futures::future::join_all(apps.iter().map(|app| {
        let reference = ConnectedAppRef {
            kind: app.kind,
            key: app.key.clone(),
        };
        let key = app.key.clone();
        let reading = list(reference);
        // Spawned so a listing past the deadline still finishes: dropping
        // it could lose a rotated OAuth token before it is saved. Only a
        // listing past the much longer limit is given up.
        let listing = tokio::spawn(
            {
                let key = key.clone();
                async move {
                    tokio::time::timeout(LATE_TOOL_LISTING_LIMIT, reading)
                        .await
                        .unwrap_or_else(|_| {
                            tracing::warn!(app = %key, "gave up a connected app's late tool listing");
                            Err(CodeModeError::Unavailable)
                        })
                }
            }
            .in_current_span(),
        );
        async move {
            match tokio::time::timeout(TOOL_LISTING_DEADLINE, listing).await {
                Ok(Ok(listed)) => listed,
                Ok(Err(_)) => Err(CodeModeError::Unavailable),
                Err(_) => {
                    tracing::warn!(app = %key, "a connected app did not list its tools in time");
                    Err(CodeModeError::Unavailable)
                }
            }
        }
    }))
    .await;

    let mut catalog = Vec::new();
    let mut unsearched = Vec::new();
    for (app, listing) in apps.into_iter().zip(listings) {
        match listing {
            Ok(tools) => catalog.extend(tools.into_iter().map(|tool| ConnectedToolMatch {
                app: app.clone(),
                tool,
            })),
            Err(error) => {
                tracing::warn!(?error, app = %app.key, "could not list a connected app's tools");
                unsearched.push(app);
            }
        }
    }
    let matches = ai_toolset::tool_search::rank(&catalog, query, |found| {
        (
            found.tool.name.as_str(),
            found.tool.description.as_deref().unwrap_or_default(),
        )
    })
    .into_iter()
    .take(MAX_TOOL_MATCHES)
    .cloned()
    .collect();
    ConnectedToolSearch {
        matches,
        unsearched,
    }
}
