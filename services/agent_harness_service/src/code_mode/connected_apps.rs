//! A code execution's connected apps, served through the session's egress.
//!
//! The program is handed the apps its agent was given (the same listing a
//! session's runtime is), and its calls go through the egress service's
//! credential resolution and actor transport, so no upstream credential
//! ever reaches the sandbox. The account a call spends is the one the
//! execution was approved for when its credential was minted, which
//! `ConnectedAppService` settles before calling here.

use agent_code_mode_core::CodeModeError;
use agent_egress_core::error::EgressError;
use agent_egress_core::service::SessionMcpExchange;
use agent_harness_outbound::egress::EgressProvisioner;
use agent_session_core::ports::AgentSessionRepo;
use {
    agent_code_mode_core::connected_apps::CallConnectedTool,
    agent_code_mode_core::connected_apps::ConnectedApp,
    agent_code_mode_core::connected_apps::ConnectedAppKind,
    agent_code_mode_core::connected_apps::ConnectedAppRef,
    agent_code_mode_core::connected_apps::ConnectedAppTools,
    agent_code_mode_core::connected_apps::ConnectedAppUse,
    agent_code_mode_core::connected_apps::ConnectedTool,
    agent_code_mode_core::connected_apps::ConnectedToolResult,
    agent_code_mode_core::connected_apps::SessionAccounts,
};
use {
    agent_egress_core::model::CustomMcpServerKey, agent_egress_core::model::McpDestination,
    agent_egress_core::model::McpServerSlug, agent_egress_core::model::SessionGrant,
};
use {agent_inmem_core::tool_gate::NativeToolGate, agent_inmem_core::tool_gate::NativeToolVerdict};
use {agent_session_core::model::AgentSessionId, agent_session_core::model::TurnPrompter};

use async_trait::async_trait;
use integrations_core::service::McpConnectionsService;
use macro_user_id::user_id::MacroUserIdStr;
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use std::sync::Arc;
use {
    integrations_inbound::toolset::ConnectMcpServer,
    integrations_inbound::toolset::ConnectMcpServerResponse,
    integrations_inbound::toolset::ConnectorToolError,
    integrations_inbound::toolset::DiscoverConnectors,
    integrations_inbound::toolset::DiscoverConnectorsResponse,
    integrations_inbound::toolset::DiscoveryRequest,
    integrations_inbound::toolset::connect_mcp_server,
};

/// Most `tools/list` pages read for one app.
pub(super) const MAX_TOOL_PAGES: usize = 20;

pub struct SessionConnectedApps<Egress, S, Sessions> {
    pub egress: Arc<Egress>,
    /// The apps a session's agent was given, over the owner's connections as
    /// the rules decide them: the listing the session's runtime gets.
    pub provisioner: EgressProvisioner<S>,
    pub sessions: Sessions,
    /// The gate native tools pass, so discovery and adding a server wait for
    /// the owner exactly as `DiscoverConnectors` and `ConnectMcpServer` do.
    pub gate: Arc<dyn NativeToolGate>,
    /// The `DiscoverConnectors` and `ConnectMcpServer` tools a program's
    /// `discover` and `addServer` run.
    pub connector_tools: agent_tools::ToolConnectorToolContext,
}

/// A use settled against the session: its grant, the account it spends and
/// the apps its agent was given.
struct Settled {
    grant: SessionGrant,
    user: MacroUserIdStr<'static>,
    apps: Vec<ConnectedApp>,
}

impl<Egress, S, Sessions> SessionConnectedApps<Egress, S, Sessions>
where
    Egress: SessionMcpExchange + 'static,
    S: McpConnectionsService,
    Sessions: AgentSessionRepo,
{
    async fn settle(&self, usage: &ConnectedAppUse) -> Result<Settled, CodeModeError> {
        let grant = self
            .egress
            .session_grant(usage.session)
            .await
            .map_err(egress_error)?;
        let user = usage.user.clone();

        let session = self
            .sessions
            .get(usage.session)
            .await
            .map_err(|_| CodeModeError::Forbidden)?;
        let (slugs, custom) = self
            .provisioner
            .advertised_all(usage.session, &grant.owner, &session.mcp_servers)
            .await
            .map_err(|error| {
                tracing::error!(?error, "could not list a session's connected apps");
                CodeModeError::Unavailable
            })?;
        let mut apps: Vec<ConnectedApp> = slugs
            .iter()
            .map(|slug| ConnectedApp {
                kind: ConnectedAppKind::App,
                key: slug.as_str().to_owned(),
                name: grant.display_name(slug),
            })
            .collect();
        apps.extend(custom.into_iter().map(|server| ConnectedApp {
            kind: ConnectedAppKind::Custom,
            key: server.key.as_str().to_owned(),
            name: server.name,
        }));

        Ok(Settled { grant, user, apps })
    }

    /// The destination for `app`, only when the agent was given it.
    fn destination(
        settled: &Settled,
        app: &ConnectedAppRef,
    ) -> Result<McpDestination, CodeModeError> {
        let given = settled
            .apps
            .iter()
            .any(|given| given.kind == app.kind && given.key == app.key);
        if !given {
            return Err(CodeModeError::NotFound);
        }

        let destination = match app.kind {
            ConnectedAppKind::App => McpServerSlug::parse(&app.key).map(McpDestination::Connected),
            ConnectedAppKind::Custom => {
                CustomMcpServerKey::parse(&app.key).map(McpDestination::Custom)
            }
        };
        destination.ok_or(CodeModeError::NotFound)
    }

    /// Pass `tool`'s call through the native tool gate under the execution's
    /// account choice: in a turn somebody else prompted, a call as the owner
    /// waits for their approval.
    async fn gate(
        &self,
        usage: &ConnectedAppUse,
        tool: &str,
        mut arguments: Value,
    ) -> Result<(), CodeModeError> {
        arguments[ai_toolset::actor::ACTING_AS] = json!(usage.acting_as);
        match self.gate.check(usage.session, tool, &arguments).await {
            NativeToolVerdict::Run => Ok(()),
            NativeToolVerdict::RunAs(user) if user == usage.user => Ok(()),
            NativeToolVerdict::RunAs(_) => Err(CodeModeError::Forbidden),
            NativeToolVerdict::Refuse(reason) => Err(CodeModeError::Invalid(reason)),
        }
    }
}

#[async_trait]
impl<Egress, S, Sessions> ConnectedAppTools for SessionConnectedApps<Egress, S, Sessions>
where
    Egress: SessionMcpExchange + 'static,
    S: McpConnectionsService,
    Sessions: AgentSessionRepo + 'static,
{
    async fn accounts(&self, session: AgentSessionId) -> Result<SessionAccounts, CodeModeError> {
        let grant = self
            .egress
            .session_grant(session)
            .await
            .map_err(egress_error)?;
        let requester = grant
            .prompter
            .as_ref()
            .and_then(TurnPrompter::acting_user)
            .cloned();
        Ok(SessionAccounts {
            owner: grant.owner,
            requester,
        })
    }

    async fn apps(&self, usage: &ConnectedAppUse) -> Result<Vec<ConnectedApp>, CodeModeError> {
        Ok(self.settle(usage).await?.apps)
    }

    async fn tools(
        &self,
        usage: &ConnectedAppUse,
        app: &ConnectedAppRef,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        let settled = self.settle(usage).await?;
        let destination = Self::destination(&settled, app)?;

        let mut tools = Vec::new();
        let mut cursor: Option<Value> = None;
        for page in 0..MAX_TOOL_PAGES {
            let params = match &cursor {
                Some(cursor) => json!({ "cursor": cursor }),
                None => json!({}),
            };
            let request =
                json!({"jsonrpc": "2.0", "id": page, "method": "tools/list", "params": params});
            let result = self
                .egress
                .exchange_as(&settled.grant, &settled.user, &destination, request)
                .await
                .map_err(egress_error)?;
            tools.extend(listed_tools(&result));

            cursor = result
                .get("nextCursor")
                .filter(|next| !next.is_null())
                .cloned();
            if cursor.is_none() {
                break;
            }
        }
        Ok(tools)
    }

    async fn call(
        &self,
        usage: &ConnectedAppUse,
        app: &ConnectedAppRef,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        let settled = self.settle(usage).await?;
        let destination = Self::destination(&settled, app)?;

        let request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": call.tool, "arguments": call.arguments},
        });
        let result = self
            .egress
            .exchange_as(&settled.grant, &settled.user, &destination, request)
            .await
            .map_err(egress_error)?;
        called_tool_result(result)
    }

    async fn discover(
        &self,
        usage: &ConnectedAppUse,
        request: DiscoveryRequest,
    ) -> Result<DiscoverConnectorsResponse, CodeModeError> {
        let arguments = json!({ "request": &request });
        self.gate(usage, "DiscoverConnectors", arguments).await?;
        DiscoverConnectors { request }
            .run(&self.connector_tools, &usage.user)
            .await
            .map_err(connector_tool_error)
    }

    async fn add_server(
        &self,
        usage: &ConnectedAppUse,
        server: ConnectMcpServer,
    ) -> Result<ConnectMcpServerResponse, CodeModeError> {
        let arguments = json!({ "url": &server.url, "serverName": &server.server_name });
        self.gate(usage, "ConnectMcpServer", arguments).await?;
        connect_mcp_server(&server, &self.connector_tools, &usage.user)
            .await
            .map_err(connector_tool_error)
    }
}

/// A refused discovery or server is the caller's to fix (400); a host
/// without the services, or a store or vendor that failed, is ours (503).
fn connector_tool_error(error: ConnectorToolError) -> CodeModeError {
    match error {
        ConnectorToolError::Refused(description) => CodeModeError::Invalid(description),
        ConnectorToolError::Unavailable { cause, .. } => {
            tracing::error!(error = ?cause, "a connector tool failed in code mode");
            CodeModeError::Unavailable
        }
    }
}

/// The tools a `tools/list` result names, skipping entries with no name.
pub(super) fn listed_tools(result: &Value) -> Vec<ConnectedTool> {
    let Some(tools) = result["tools"].as_array() else {
        return Vec::new();
    };
    tools
        .iter()
        .filter_map(|tool| {
            Some(ConnectedTool {
                name: tool["name"].as_str()?.to_owned(),
                description: tool["description"].as_str().map(str::to_owned),
                input_schema: tool
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({"type": "object"})),
            })
        })
        .collect()
}

/// Decodes a `tools/call` result. A reply that breaks the MCP result shape,
/// such as a non-boolean `isError`, fails rather than reading as success.
pub(super) fn called_tool_result(result: Value) -> Result<ConnectedToolResult, CodeModeError> {
    let result: CallToolResult = serde_json::from_value(result).map_err(|error| {
        tracing::warn!(%error, "a connected app answered a malformed tools/call result");
        CodeModeError::ConnectedAppUnreachable
    })?;
    let content = result
        .content
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<Value>, _>>()
        .map_err(|error| {
            tracing::error!(%error, "a tools/call content block could not be re-encoded");
            CodeModeError::Unavailable
        })?;
    Ok(ConnectedToolResult {
        is_error: result.is_error.unwrap_or(false),
        content,
        structured_content: result
            .structured_content
            .filter(|content| !content.is_null()),
    })
}

pub(super) fn egress_error(error: EgressError) -> CodeModeError {
    match error {
        EgressError::Unauthenticated(_) | EgressError::SessionClosed => CodeModeError::Forbidden,
        EgressError::UnknownServer(_)
        | EgressError::UnknownCustomServer(_)
        | EgressError::Unroutable(_) => CodeModeError::NotFound,
        EgressError::Upstream(_) => {
            tracing::warn!(%error, "a connected app could not be reached");
            CodeModeError::ConnectedAppUnreachable
        }
        EgressError::RateLimited { retry_after } => {
            CodeModeError::ConnectedAppRateLimited { retry_after }
        }
        error => {
            tracing::error!(%error, "a connected app could not be reached");
            CodeModeError::Unavailable
        }
    }
}

#[cfg(test)]
mod test;
