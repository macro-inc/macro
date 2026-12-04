//! A routine code step's apps: the routine from the scheduler's store, and
//! its owner's connections through the egress, as its Ask AI step reaches
//! them.

use std::sync::Arc;

use agent_code_mode::domain::CodeModeError;
use agent_code_mode::domain::connected_apps::routine::{
    DeclaringRoutine, RoutineAppTools, RoutineAppUse, RoutineRuns,
};
use agent_code_mode::domain::connected_apps::{
    CallConnectedTool, ConnectedApp, ConnectedAppKind, ConnectedTool, ConnectedToolResult,
};
use agent_egress::domain::model::{McpServerSlug, RoutineAppGrant};
use agent_egress::domain::service::RoutineMcpExchange;
use async_trait::async_trait;
use connectors::{ConnectionManagementService, ConnectorId, McpConnectionsService};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use routine_program::RoutineProgram;
use scheduled_action::domain::ports::{ScheduledActionRepo, SubRoutines};
use serde_json::json;

use crate::code_mode::connected_apps::{egress_error, listed_tools, tool_result};
use crate::routine_sessions::RoutineConnectedApps;

/// Routines as the scheduler stores them.
pub struct StoredRoutineRuns<Repo>(pub Arc<Repo>);

#[async_trait]
impl<Repo> RoutineRuns for StoredRoutineRuns<Repo>
where
    Repo: ScheduledActionRepo + SubRoutines,
{
    #[tracing::instrument(name = "routine_code.declaring_routine", skip_all, err, fields(routine_id = %routine))]
    async fn routine(&self, routine: Uuid) -> Result<Option<DeclaringRoutine>, CodeModeError> {
        let unavailable = |error: anyhow::Error| {
            tracing::error!(?error, "could not read a routine for its code step's apps");
            CodeModeError::Unavailable
        };
        let Some(action) = self.0.get_action(&routine).await.map_err(unavailable)? else {
            return Ok(None);
        };
        let Ok(owner) = action.owner_user() else {
            return Ok(None);
        };
        // A task that no longer parses declares nothing a step could use.
        let apps = RoutineProgram::from_task(&action.task)
            .map(|program| program.mcp_servers)
            .unwrap_or_default()
            .into_iter()
            .map(|app| ConnectedApp {
                kind: ConnectedAppKind::App,
                key: app.app_slug,
                name: app.server_name,
            })
            .collect();
        let run = self
            .0
            .running_run(&routine)
            .await
            .map_err(unavailable)?
            .map(|run| run.run_id);
        Ok(Some(DeclaringRoutine {
            owner: owner.clone(),
            apps,
            run,
        }))
    }
}

/// The owner's connections, reached through the egress.
pub struct EgressRoutineApps<Egress, S> {
    pub egress: Arc<Egress>,
    pub connections: RoutineConnectedApps<S>,
}

impl<Egress, S> EgressRoutineApps<Egress, S> {
    /// What the egress may reach for `usage`: the declared apps the owner
    /// connected, in the owner's account, for its run.
    fn grant(usage: &RoutineAppUse) -> RoutineAppGrant {
        RoutineAppGrant {
            owner: usage.owner.clone(),
            run: usage.run,
            apps: usage
                .apps
                .iter()
                .filter_map(|app| ConnectorId::parse(&app.key).ok())
                .collect(),
        }
    }
}

#[async_trait]
impl<Egress, S> RoutineAppTools for EgressRoutineApps<Egress, S>
where
    Egress: RoutineMcpExchange + 'static,
    S: McpConnectionsService + ConnectionManagementService,
{
    /// Compared as apps, as an Ask AI step's are: a routine saved with an
    /// alias requires the app the connections answer under.
    #[tracing::instrument(name = "routine_code.connected_apps", skip_all, err, fields(apps = apps.len()))]
    async fn connected(
        &self,
        owner: &MacroUserIdStr<'static>,
        apps: &[ConnectedApp],
    ) -> Result<Vec<ConnectedApp>, CodeModeError> {
        let connected: Vec<ConnectorId> = self
            .connections
            .connected_app_slugs(owner)
            .await
            .map_err(|error| {
                tracing::error!(?error, "could not list a routine owner's connected apps");
                CodeModeError::Unavailable
            })?
            .iter()
            .filter_map(|slug| ConnectorId::parse(slug).ok())
            .collect();
        Ok(apps
            .iter()
            .filter(|app| ConnectorId::parse(&app.key).is_ok_and(|id| connected.contains(&id)))
            .cloned()
            .collect())
    }

    async fn tools(
        &self,
        usage: &RoutineAppUse,
        app: &ConnectedApp,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        let slug = McpServerSlug::parse(&app.key).ok_or(CodeModeError::NotFound)?;
        let result = self
            .egress
            .routine_exchange(
                &Self::grant(usage),
                &slug,
                json!({"jsonrpc": "2.0", "id": 0, "method": "tools/list", "params": {}}),
            )
            .await
            .map_err(egress_error)?;
        Ok(listed_tools(&result))
    }

    async fn call(
        &self,
        usage: &RoutineAppUse,
        app: &ConnectedApp,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        let slug = McpServerSlug::parse(&app.key).ok_or(CodeModeError::NotFound)?;
        let result = self
            .egress
            .routine_exchange(
                &Self::grant(usage),
                &slug,
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": {"name": call.tool, "arguments": call.arguments},
                }),
            )
            .await
            .map_err(egress_error)?;
        Ok(tool_result(&result))
    }
}
