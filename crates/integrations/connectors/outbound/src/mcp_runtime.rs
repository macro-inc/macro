//! The MCP client the connectors dial with: rmcp sessions, and the toolset
//! built over a user's dialed sessions.

use ai_toolset::{
    RequestContext, RequestSchema, SearchableTool, ToolCallFuture, ToolInfo, ToolSet,
};
use connectors_core::ports::{DialedServer, McpRuntime};
use mcp_toolset::{ConnectedServer, McpServer, RemoteMcpToolSet};

/// The rmcp client: sessions are [`McpServer`]s and a user's tools are
/// [`UserMcpTools`].
#[derive(Clone, Copy, Debug, Default)]
pub struct RmcpRuntime;

impl McpRuntime for RmcpRuntime {
    type Server = McpServer;
    type Tools = UserMcpTools;

    async fn assemble(servers: Vec<DialedServer<McpServer>>) -> UserMcpTools {
        let servers = servers
            .into_iter()
            .map(|server| ConnectedServer {
                name: server.name,
                client: server.client,
            })
            .collect();
        UserMcpTools::new(RemoteMcpToolSet::from_connected(servers, None).await)
    }
}

/// The MCP tools loaded for a user: one toolset over the servers their
/// usable connections dialed, built by
/// [`McpConnectionsService::toolset`](connectors_core::service::McpConnectionsService::toolset).
pub struct UserMcpTools(RemoteMcpToolSet);

impl UserMcpTools {
    /// The tools of servers already dialed.
    fn new(tools: RemoteMcpToolSet) -> Self {
        Self(tools)
    }

    /// Returns `true` when no tools were discovered.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The full catalog of MCP tools for on-demand loading via tool search.
    pub fn catalog(&self) -> Vec<SearchableTool> {
        self.0.searchable_catalog()
    }
}

impl connectors_core::ports::UserToolset for UserMcpTools {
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
        self.0
            .dispatch_tool_call(context, request_context, tool_name, json)
    }

    fn request_schemas(&self) -> Option<Vec<RequestSchema>> {
        ToolSet::<Context>::request_schemas(&self.0)
    }

    fn searchable_catalog(&self) -> Vec<SearchableTool> {
        self.catalog()
    }

    fn searchable_toolset_names(&self) -> Vec<String> {
        ToolSet::<Context>::searchable_toolset_names(&self.0)
    }

    fn routing_description<'a>(&'a self, tool_name: &'a str) -> Option<ToolInfo> {
        ToolSet::<Context>::routing_description(&self.0, tool_name)
    }
}
