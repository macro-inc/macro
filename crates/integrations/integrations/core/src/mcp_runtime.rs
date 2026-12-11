//! The MCP client the connectors dial with: rmcp sessions, and the toolset
//! built over a user's dialed sessions. The aliases here are the services as
//! every process composes them, so consumers name them without reaching a
//! source or `integration_catalog`.

use crate::ports::{DialedServer, McpRuntime};
use crate::served::{AuditSink, CallScope, CallStatus, ServedBy};
use ai_toolset::{
    RequestContext, RequestSchema, SearchableTool, ToolCallFuture, ToolInfo, ToolSet, ToolSetError,
};
use mcp_toolset::{ConnectedServer, McpServer, RemoteMcpToolSet};
use std::sync::Arc;

/// The MCP method every audited tool call is.
const TOOLS_CALL: &str = "tools/call";

/// The rmcp client: sessions are [`McpServer`]s and a user's tools are
/// [`UserMcpTools`].
#[derive(Clone, Copy, Debug, Default)]
pub struct RmcpRuntime;

impl McpRuntime for RmcpRuntime {
    type Server = McpServer;
    type Tools = UserMcpTools;

    async fn assemble(
        servers: Vec<DialedServer<McpServer>>,
        audit: Arc<dyn AuditSink>,
    ) -> UserMcpTools {
        // By each server's position: two servers can share a display name.
        let mut served = Vec::with_capacity(servers.len());
        let servers = servers
            .into_iter()
            .map(|server| {
                served.push((server.scope, server.by));
                ConnectedServer {
                    name: server.name,
                    client: server.client,
                }
            })
            .collect();
        UserMcpTools {
            tools: RemoteMcpToolSet::from_connected(servers, None).await,
            audit,
            served: Arc::new(served),
        }
    }
}

/// The MCP tools loaded for a user: one toolset over the servers their
/// usable connections dialed, built by
/// [`McpConnectionsService::toolset`](crate::service::McpConnectionsService::toolset).
///
/// Each tool call is recorded once, with who served it, through the
/// connectors' audit sink.
pub struct UserMcpTools {
    tools: RemoteMcpToolSet,
    audit: Arc<dyn AuditSink>,
    /// Each server's scope and who serves it, by its position in the list
    /// the toolset was built from.
    served: Arc<Vec<(CallScope, ServedBy)>>,
}

impl UserMcpTools {
    /// Returns `true` when no tools were discovered.
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }

    /// The full catalog of MCP tools for on-demand loading via tool search.
    pub fn catalog(&self) -> Vec<SearchableTool> {
        self.tools.searchable_catalog()
    }

    /// Record one call to `tool_name` that ended as `result` after
    /// `duration`. A tool this toolset doesn't have reached nobody and is
    /// not recorded.
    fn record(
        &self,
        tool_name: &str,
        result: &Result<ai_toolset::ToolResult<serde_json::Value>, ToolSetError>,
        duration: std::time::Duration,
    ) {
        let status = match result {
            Ok(Ok(_)) => CallStatus::Ok,
            Ok(Err(_)) => CallStatus::ToolError,
            Err(ToolSetError::NotFound(_)) => return,
            Err(_) => CallStatus::Failed,
        };
        let Some((scope, by)) = self
            .tools
            .server_position_of(tool_name)
            .and_then(|position| self.served.get(position))
        else {
            return;
        };
        let tool = match ToolSet::<()>::routing_description(&self.tools, tool_name) {
            Some(ToolInfo::ExternalTool { tool_name, .. }) => tool_name,
            _ => tool_name.to_owned(),
        };
        self.audit
            .record(scope.served(by.clone(), TOOLS_CALL, tool, status, duration));
    }
}

impl crate::ports::UserToolset for UserMcpTools {
    fn is_empty(&self) -> bool {
        UserMcpTools::is_empty(self)
    }
}

impl<Context: Send + Sync + 'static> ToolSet<Context> for UserMcpTools {
    fn dispatch_tool_call<'a>(
        &'a self,
        context: Context,
        request_context: RequestContext,
        tool_name: &'a str,
        json: &'a serde_json::Value,
    ) -> ToolCallFuture<'a> {
        Box::pin(async move {
            let started = std::time::Instant::now();
            let result = self
                .tools
                .dispatch_tool_call(context, request_context, tool_name, json)
                .await;
            self.record(tool_name, &result, started.elapsed());
            result
        })
    }

    fn request_schemas(&self) -> Option<Vec<RequestSchema>> {
        ToolSet::<Context>::request_schemas(&self.tools)
    }

    fn searchable_catalog(&self) -> Vec<SearchableTool> {
        self.catalog()
    }

    fn searchable_toolset_names(&self) -> Vec<String> {
        ToolSet::<Context>::searchable_toolset_names(&self.tools)
    }

    fn routing_description<'a>(&'a self, tool_name: &'a str) -> Option<ToolInfo> {
        ToolSet::<Context>::routing_description(&self.tools, tool_name)
    }
}

/// The services as every process composes them: over rmcp sessions.
pub type Connectors = crate::service::Connectors<RmcpRuntime>;
/// Proof that a connection may be dialed for MCP tools, over rmcp sessions.
pub type McpHandle = crate::models::McpHandle<mcp_toolset::McpServer>;
/// Everything one user has, over rmcp sessions.
pub type McpConnections = crate::models::McpConnections<mcp_toolset::McpServer>;
/// Proof that a session's scope allows a destination, over rmcp sessions.
pub type Permitted<'a> = crate::models::Permitted<'a, mcp_toolset::McpServer>;
