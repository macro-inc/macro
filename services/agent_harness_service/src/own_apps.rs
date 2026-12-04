//! A person's own connected apps outside any session: their usable
//! connections from the connectors service, and their calls through the
//! egress's account exchange, which holds nothing for approval because the
//! person spends only their own access. An artifact's page calls as its own
//! caller, so its upstream MCP sessions and spans stay apart from the
//! person's.

use std::sync::Arc;

use agent_code_mode::domain::CodeModeError;
use agent_code_mode::domain::connected_apps::own::{OwnAppCaller, OwnAppTools, OwnAppUse};
use agent_code_mode::domain::connected_apps::{
    CallConnectedTool, ConnectedApp, ConnectedAppKind, ConnectedTool, ConnectedToolResult,
};
use agent_egress::domain::model::{McpDestination, McpServerSlug, OwnCaller};
use agent_egress::domain::service::AccountMcpExchange;
use async_trait::async_trait;
use connectors::{ConnectionManagementService, McpConnectionsService};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};

use crate::code_mode::connected_apps::{egress_error, listed_tools, tool_result};
use crate::routine_sessions::RoutineConnectedApps;

/// The person's connections, reached through the egress.
pub struct EgressOwnApps<Egress, S> {
    pub egress: Arc<Egress>,
    pub connections: RoutineConnectedApps<S>,
}

impl<Egress, S> EgressOwnApps<Egress, S>
where
    Egress: AccountMcpExchange + 'static,
{
    /// One exchange with `app`, as the caller `usage` admitted.
    async fn exchange(
        &self,
        usage: &OwnAppUse,
        app: &ConnectedApp,
        request: Value,
    ) -> Result<Value, CodeModeError> {
        let slug = McpServerSlug::parse(&app.key).ok_or(CodeModeError::NotFound)?;
        let caller = match usage.caller {
            OwnAppCaller::Person => OwnCaller::Account,
            OwnAppCaller::Page { artifact, .. } => OwnCaller::Artifact(artifact),
        };
        self.egress
            .exchange_own(
                &usage.user,
                caller,
                &McpDestination::Connected(slug),
                request,
            )
            .await
            .map_err(egress_error)
    }
}

#[async_trait]
impl<Egress, S> OwnAppTools for EgressOwnApps<Egress, S>
where
    Egress: AccountMcpExchange + 'static,
    S: McpConnectionsService + ConnectionManagementService,
{
    #[tracing::instrument(name = "connected_app.own_apps", skip_all, err)]
    async fn connected(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ConnectedApp>, CodeModeError> {
        let usable = self.connections.usable(user).await.map_err(|error| {
            tracing::error!(?error, "could not list a person's connected apps");
            CodeModeError::Unavailable
        })?;
        Ok(usable
            .into_iter()
            .map(|app| ConnectedApp {
                kind: ConnectedAppKind::App,
                key: app.app_slug,
                name: app.server_name,
            })
            .collect())
    }

    async fn tools(
        &self,
        usage: &OwnAppUse,
        app: &ConnectedApp,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        let result = self
            .exchange(
                usage,
                app,
                json!({"jsonrpc": "2.0", "id": 0, "method": "tools/list", "params": {}}),
            )
            .await?;
        Ok(listed_tools(&result))
    }

    async fn call(
        &self,
        usage: &OwnAppUse,
        app: &ConnectedApp,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        let result = self
            .exchange(
                usage,
                app,
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": {"name": call.tool, "arguments": call.arguments},
                }),
            )
            .await?;
        Ok(tool_result(&result))
    }
}
