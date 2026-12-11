//! The toolset over connected servers.

use tracing::Instrument as _;

use crate::McpServer;
use crate::call_tool_result::CallToolResultExt;
use crate::mangle::{Mangled, MangledName};
use ai_toolset::{
    RequestContext, RequestSchema, SearchableTool, ToolCallError, ToolInfo, ToolResult, ToolSet,
    ToolSetError,
};
use rmcp::RoleClient;
use rmcp::model::{CallToolRequestParams, CallToolResult, Tool};
use rmcp::service::Peer;
use schemars::Schema;
use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Errors from MCP tool dispatch.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The requested tool was not found on any connected server.
    #[error("unknown tool: {0}")]
    UnknownTool(String),
    /// A tool invocation failed.
    #[error("tool call failed: {0}")]
    ToolCall(String),
    /// The turn was cancelled before the server answered; the server may
    /// still have done the work.
    #[error("Stopped before the tool replied; the server may still have completed it.")]
    Cancelled,
}

/// One live server and the name its tools are exposed under.
pub struct ConnectedServer {
    /// The server segment of every mangled name, e.g. `Linear`.
    pub name: String,
    /// The open session. Listing its tools is this toolset's job.
    pub client: McpServer,
}

/// A server whose tools are already listed, sharing its session with whoever
/// else holds the `Arc`.
///
/// Dropping the toolset built from these does not close the session while
/// another owner, such as a pool, still holds it.
pub struct ListedServer {
    /// The server segment of every mangled name, e.g. `Linear`.
    pub name: String,
    /// The open session.
    pub client: Arc<McpServer>,
    /// Tools `tools/list` already returned for `client`.
    pub tools: Vec<Tool>,
    /// Whether calls carry the caller's trace context to this server.
    pub trace_context: TraceContext,
}

/// Whether this toolset puts the caller's W3C trace context in each call's
/// `_meta` (SEP-414), so the server's work joins the caller's trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceContext {
    /// A server we run in this process's trace: the harness's internal MCP.
    Propagate,
    /// Any other server: this toolset adds nothing to its requests. (Calls
    /// that go through the egress proxy get context from the proxy's own
    /// upstream exchange.)
    Withhold,
}

struct RegisteredTool {
    peer: Peer<RoleClient>,
    tool: Tool,
    /// The name the server was registered under, before mangling.
    server: Arc<str>,
    /// The server's position in the list the toolset was built from.
    position: usize,
    trace_context: TraceContext,
}

/// Dispatches tool calls to connected MCP servers using name-mangled routing.
///
/// Every tool is exposed as `mcp__<server_name>__<tool_name>` to guarantee
/// uniqueness across servers.
///
/// Cheap to clone: every clone shares the same live sessions, which stay open
/// until the last clone is dropped. A host that keeps one across turns hands
/// out clones and composes them like any other toolset.
#[derive(Clone)]
pub struct RemoteMcpToolSet(Arc<Registered>);

struct Registered {
    tools: BTreeMap<MangledName, RegisteredTool>,
    /// Kept alive so the background transport tasks aren't cancelled.
    ///
    /// Shared with any pool that handed the sessions in, so this toolset
    /// dropping is not what closes them.
    _connections: Vec<Arc<McpServer>>,
    /// Who the servers belong to, for correlating tool-call failures in logs.
    subject: Option<String>,
}

impl RemoteMcpToolSet {
    /// Discover every server's tools and register them.
    ///
    /// `subject` names whose servers these are, for logs only. A server that
    /// fails to list its tools is skipped with a warning: one bad server must
    /// not take the others' tools with it.
    #[tracing::instrument(skip_all, fields(servers = servers.len(), subject = ?subject))]
    pub async fn from_connected(servers: Vec<ConnectedServer>, subject: Option<String>) -> Self {
        let listings = futures::future::join_all(servers.into_iter().enumerate().map(
            |(position, server)| async move {
                match server
                    .client
                    .list_all_tools()
                    .instrument(tracing::info_span!("agent.mcp.list_tools", server = %server.name))
                    .await
                {
                    Ok(tools) => Some((position, server.name, server.client, tools)),
                    Err(error) => {
                        tracing::warn!(
                            server = %server.name,
                            error = ?error,
                            "failed to list tools; skipping the server"
                        );
                        let _ = server.client.cancel().await;
                        None
                    }
                }
            },
        ))
        .await;

        let mut tools = BTreeMap::new();
        let mut connections = Vec::new();
        for (position, server_name, client, server_tools) in listings.into_iter().flatten() {
            let server = ListedServer {
                name: server_name,
                client: Arc::new(client),
                tools: server_tools,
                trace_context: TraceContext::Withhold,
            };
            register_server(&mut tools, &mut connections, position, server, &subject);
        }

        Self(Arc::new(Registered {
            tools,
            _connections: connections,
            subject,
        }))
    }

    /// Register tools that were already listed on `servers`.
    ///
    /// `subject` names whose servers these are, for logs only. The sessions
    /// stay open until the last `Arc` drops, so a pool can hand the same
    /// session to every turn without another handshake.
    pub fn from_listed(servers: Vec<ListedServer>, subject: Option<String>) -> Self {
        let mut tools = BTreeMap::new();
        let mut connections = Vec::new();
        for (position, server) in servers.into_iter().enumerate() {
            register_server(&mut tools, &mut connections, position, server, &subject);
        }

        Self(Arc::new(Registered {
            tools,
            _connections: connections,
            subject,
        }))
    }

    /// The name of the server a mangled tool name reaches, as it was
    /// registered. Unlike the name's server segment, which another server's
    /// name can sanitize or truncate to, this says which server it is.
    pub fn server_of(&self, mangled: &str) -> Option<&str> {
        self.0
            .tools
            .get(&MangledName(mangled.to_owned()))
            .map(|entry| &*entry.server)
    }

    /// The position, in the list this toolset was built from, of the server
    /// a mangled tool name reaches. Unlike [`Self::server_of`], it tells
    /// apart two servers registered under one name.
    pub fn server_position_of(&self, mangled: &str) -> Option<usize> {
        self.0
            .tools
            .get(&MangledName(mangled.to_owned()))
            .map(|entry| entry.position)
    }

    /// Returns `true` when no tools were discovered.
    pub fn is_empty(&self) -> bool {
        self.0.tools.is_empty()
    }

    /// How many tools were discovered across every connected server.
    pub fn len(&self) -> usize {
        self.0.tools.len()
    }

    /// The full catalog of MCP tools (mangled name + description + input
    /// schema) for on-demand loading via tool search.
    pub fn searchable_catalog(&self) -> Vec<SearchableTool> {
        self.0
            .tools
            .iter()
            .map(|(mangled, entry)| SearchableTool {
                name: mangled.as_str().to_string(),
                description: entry
                    .tool
                    .description
                    .as_deref()
                    .unwrap_or_default()
                    .to_string(),
                schema: Schema::from((*entry.tool.input_schema).clone()),
            })
            .collect()
    }

    /// Distinct names of the connected MCP servers that contributed tools,
    /// sorted for a stable prompt. Derived from the mangled tool keys so it
    /// reflects the servers actually serving searchable tools this request.
    fn toolset_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .0
            .tools
            .keys()
            .filter_map(|mangled| MangledName::parse(mangled.as_str()))
            .map(|(server, _tool)| server.to_string())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    #[tracing::instrument(skip(self, arguments), fields(subject = ?self.0.subject))]
    async fn call_tool(
        &self,
        name: &str,
        arguments: serde_json::Map<String, serde_json::Value>,
    ) -> Result<CallToolResult, Error> {
        let result = self.send_tool_call(name, arguments).await;
        // The event `#[instrument(err)]` emits. A server's error can quote
        // the call, so inside `genai_telemetry::withhold_content` it says
        // only that the call failed.
        if let Err(error) = &result {
            if genai_telemetry::content_withheld() {
                tracing::error!(
                    error = "the tool call failed; its text is withheld with the call's content"
                );
            } else {
                tracing::error!(error = %error);
            }
        }
        result
    }

    async fn send_tool_call(
        &self,
        name: &str,
        arguments: serde_json::Map<String, serde_json::Value>,
    ) -> Result<CallToolResult, Error> {
        let key = MangledName(name.to_owned());
        let entry = self
            .0
            .tools
            .get(&key)
            .ok_or_else(|| Error::UnknownTool(name.to_owned()))?;

        let mut params =
            CallToolRequestParams::new(entry.tool.name.clone()).with_arguments(arguments);
        if entry.trace_context == TraceContext::Propagate {
            genai_telemetry::propagation::inject_mcp(
                &tracing::Span::current(),
                params.meta.get_or_insert_with(Default::default),
            );
        }

        entry
            .peer
            .call_tool(params)
            .await
            .map_err(|e| Error::ToolCall(call_error(&e)))
    }
}

/// What a failed call says to the model and the transcript. rmcp names a
/// failed send by its transport's Rust type, kilobytes of generics that say
/// nothing; the error under it says what went wrong.
fn call_error(error: &rmcp::ServiceError) -> String {
    match error {
        rmcp::ServiceError::TransportSend(send) => {
            format!("the MCP server call failed: {}", send.error)
        }
        other => other.to_string(),
    }
}

fn register_server(
    tools: &mut BTreeMap<MangledName, RegisteredTool>,
    connections: &mut Vec<Arc<McpServer>>,
    position: usize,
    listed: ListedServer,
    subject: &Option<String>,
) {
    let ListedServer {
        name: server_name,
        client,
        tools: server_tools,
        trace_context,
    } = listed;
    let server_name = server_name.as_str();
    let server: Arc<str> = server_name.into();
    for tool in server_tools {
        let Mangled {
            name: mangled,
            sanitized,
        } = Mangled::new(server_name, &tool.name);

        if sanitized {
            tracing::warn!(
                subject = ?subject,
                server = %server_name,
                tool = %tool.name,
                %mangled,
                "sanitized tool name to satisfy the provider tool-name pattern"
            );
        }

        if tools.contains_key(&mangled) {
            tracing::warn!(
                subject = ?subject,
                server = %server_name,
                tool = %tool.name,
                %mangled,
                "skipping duplicate tool"
            );
            continue;
        }

        tools.insert(
            mangled,
            RegisteredTool {
                peer: client.peer().clone(),
                tool,
                server: Arc::clone(&server),
                position,
                trace_context,
            },
        );
    }
    connections.push(client);
}

impl<Context: Send + Sync + 'static> ToolSet<Context> for RemoteMcpToolSet {
    fn dispatch_tool_call<'a>(
        &'a self,
        _context: Context,
        request_context: RequestContext,
        tool_name: &'a str,
        json: &'a serde_json::Value,
    ) -> Pin<
        Box<dyn Future<Output = Result<ToolResult<serde_json::Value>, ToolSetError>> + 'a + Send>,
    > {
        Box::pin(async move {
            let arguments = match json {
                serde_json::Value::Object(map) => map.clone(),
                _ => serde_json::Map::new(),
            };

            // The agent loop waits for running tools on cancel, and a server
            // may hold a call indefinitely (owner approval). Dropping the call
            // sends `notifications/cancelled`, so the server stops too.
            let call = tokio::select! {
                biased;
                () = request_context.cancel.cancelled() => Err(Error::Cancelled),
                result = self.call_tool(tool_name, arguments) => result,
            };
            let result = match call {
                Ok(result) => result,
                Err(Error::UnknownTool(name)) => {
                    return Err(ToolSetError::NotFound(name));
                }
                Err(e) => {
                    let description = e.to_string();
                    return Ok(Err(ToolCallError {
                        internal_error: anyhow::anyhow!("{}", &description),
                        description,
                    }));
                }
            };

            if result.is_error.unwrap_or(false) {
                let description = result.error_description();
                Ok(Err(ToolCallError {
                    internal_error: anyhow::anyhow!("{}", &description),
                    description,
                }))
            } else {
                Ok(Ok(result.into_value()))
            }
        })
    }

    fn request_schemas(&self) -> Option<Vec<RequestSchema>> {
        let schemas: Vec<_> = self
            .0
            .tools
            .iter()
            .map(|(mangled, entry)| RequestSchema {
                name: mangled.as_str().to_string(),
                description: entry
                    .tool
                    .description
                    .as_deref()
                    .unwrap_or_default()
                    .to_string(),
                schema: Schema::from((*entry.tool.input_schema).clone()),
            })
            .collect();

        if schemas.is_empty() {
            None
        } else {
            Some(schemas)
        }
    }

    fn searchable_catalog(&self) -> Vec<SearchableTool> {
        RemoteMcpToolSet::searchable_catalog(self)
    }

    fn searchable_toolset_names(&self) -> Vec<String> {
        self.toolset_names()
    }

    fn routing_description<'a>(&'a self, tool_name: &'a str) -> Option<ToolInfo> {
        let (server_name, original_name) = MangledName::parse(tool_name)?;
        let key = MangledName(tool_name.to_owned());
        let display_name = self
            .0
            .tools
            .get(&key)
            .and_then(|entry| entry.tool.title.clone());
        Some(ToolInfo::ExternalTool {
            service_name: server_name.to_owned(),
            tool_name: original_name.to_owned(),
            display_name,
        })
    }
}
