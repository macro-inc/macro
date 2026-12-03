//! An agent teammate's own connected apps, served through the egress
//! service's credential resolution and budgeted transport: the same upstream
//! answers a session gets, over everything the teammate connected, with no
//! session and nothing held for approval.

use agent_code_mode_core::CodeModeError;
use agent_egress_core::service::AccountMcpExchange;
use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use std::sync::Arc;
use team_agents_core::models::TeamAgentManager;
use team_agents_core::ports::TeamAgentManagers;
use {
    agent_code_mode_core::connected_apps::CallConnectedTool,
    agent_code_mode_core::connected_apps::ConnectedApp,
    agent_code_mode_core::connected_apps::ConnectedAppKind,
    agent_code_mode_core::connected_apps::ConnectedAppRef,
    agent_code_mode_core::connected_apps::ConnectedTool,
    agent_code_mode_core::connected_apps::ConnectedToolResult,
};
use {
    agent_code_mode_core::teammate_apps::OwnConnectedApps,
    agent_code_mode_core::teammate_apps::Teammates,
};
use {
    agent_egress_core::model::CustomMcpServerKey, agent_egress_core::model::McpDestination,
    agent_egress_core::model::McpServerSlug,
};
use {connectors_core::models::ConnectorKey, connectors_core::service::McpConnectionsService};

use super::connected_apps::{MAX_TOOL_PAGES, egress_error, listed_tools};

#[cfg(test)]
mod test;

/// Agent teammates are the accounts with a `team_agents` row.
pub struct TeamAgentTeammates<Managers>(pub Managers);

#[async_trait]
impl<Managers: TeamAgentManagers> Teammates for TeamAgentTeammates<Managers> {
    async fn is_teammate(&self, user: &MacroUserIdStr<'static>) -> Result<bool, CodeModeError> {
        match self.0.manager(user).await {
            Ok(manager) => Ok(manager != TeamAgentManager::NotATeammate),
            Err(error) => {
                tracing::error!(?error, "could not read whether an account is a teammate");
                Err(CodeModeError::Unavailable)
            }
        }
    }
}

/// An account's own connections, reached through the egress service.
pub struct AccountConnectedApps<Egress, S> {
    pub egress: Arc<Egress>,
    pub connections: Arc<S>,
}

impl<Egress, S> AccountConnectedApps<Egress, S>
where
    Egress: AccountMcpExchange + 'static,
    S: McpConnectionsService,
{
    /// The destination `app` names; whether the account holds it is the
    /// egress service's to answer.
    fn destination(app: &ConnectedAppRef) -> Result<McpDestination, CodeModeError> {
        let destination = match app.kind {
            ConnectedAppKind::App => McpServerSlug::parse(&app.key).map(McpDestination::Connected),
            ConnectedAppKind::Custom => {
                CustomMcpServerKey::parse(&app.key).map(McpDestination::Custom)
            }
        };
        destination.ok_or(CodeModeError::NotFound)
    }
}

#[async_trait]
impl<Egress, S> OwnConnectedApps for AccountConnectedApps<Egress, S>
where
    Egress: AccountMcpExchange + 'static,
    S: McpConnectionsService,
{
    async fn apps(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ConnectedApp>, CodeModeError> {
        let connections = self.connections.connections(user).await.map_err(|error| {
            tracing::error!(?error, "could not read an account's connections");
            CodeModeError::Unavailable
        })?;
        let name = |key: &ConnectorKey| {
            connections
                .handles()
                .find(|handle| handle.key() == key)
                .map_or_else(|| key.to_string(), |handle| handle.name().to_owned())
        };
        Ok(connections
            .destinations()
            .iter()
            .map(|key| match key {
                ConnectorKey::App(app) => ConnectedApp {
                    kind: ConnectedAppKind::App,
                    key: app.as_str().to_owned(),
                    name: name(key),
                },
                ConnectorKey::Server(url) => ConnectedApp {
                    kind: ConnectedAppKind::Custom,
                    key: CustomMcpServerKey::for_url(url.as_str())
                        .as_str()
                        .to_owned(),
                    name: name(key),
                },
            })
            .collect())
    }

    async fn tools(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectedAppRef,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        let destination = Self::destination(app)?;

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
                .exchange_own(user, &destination, request)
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
        user: &MacroUserIdStr<'static>,
        app: &ConnectedAppRef,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        let destination = Self::destination(app)?;

        let request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": call.tool, "arguments": call.arguments},
        });
        let result = self
            .egress
            .exchange_own(user, &destination, request)
            .await
            .map_err(egress_error)?;
        Ok(ConnectedToolResult {
            is_error: result["isError"].as_bool().unwrap_or(false),
            content: result["content"].as_array().cloned().unwrap_or_default(),
            structured_content: result
                .get("structuredContent")
                .filter(|content| !content.is_null())
                .cloned(),
        })
    }
}
