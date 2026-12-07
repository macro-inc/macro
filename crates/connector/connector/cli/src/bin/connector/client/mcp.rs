//! `mcp <conn> tools` and `mcp <conn> call <tool> <json>`: an rmcp client on
//! the connection's MCP endpoint, the proxy's root
//! (`ConnectorClient::mcp_url`), with the user's bearer; the service swaps
//! in the connection's credential.

use clap::{Args, Subcommand};
use connector_core::model::ConnectionId;
use rmcp::RoleClient;
use rmcp::ServiceExt;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
    JsonObject, ProtocolVersion, Tool,
};
use rmcp::service::{RunningService, ServiceError};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rootcause::{Report, report};

use super::{Session, print_json};

/// The client name MCP servers are told.
const CLIENT_NAME: &str = "connector-cli";

/// `mcp`.
#[derive(Args, Debug)]
pub(crate) struct McpArgs {
    /// The connection's ID (an MCP provider's).
    conn: String,
    #[command(subcommand)]
    action: McpAction,
}

#[derive(Subcommand, Debug)]
enum McpAction {
    /// `tools/list`: every tool's name, and its description's first line.
    Tools,
    /// `tools/call`: the result as JSON.
    Call {
        /// The tool's name.
        tool: String,
        /// The arguments, a JSON object.
        #[arg(default_value = "{}")]
        arguments: String,
    },
}

/// A running MCP client.
pub(crate) type McpClient = RunningService<RoleClient, ClientConfig>;

/// Why an MCP client couldn't start.
#[derive(Debug, thiserror::Error)]
pub(crate) enum OpenError {
    /// No bearer token.
    #[error("no bearer token")]
    Bearer,
    /// The `initialize` handshake failed.
    #[error("MCP initialize failed: {0}")]
    Initialize(#[source] Box<rmcp::service::ClientInitializeError>),
}

/// `initialize` on connection `conn`'s MCP endpoint.
pub(crate) async fn open(session: &Session, conn: &ConnectionId) -> Result<McpClient, OpenError> {
    let bearer = session.bearer().await.map_err(|_| OpenError::Bearer)?;
    let config = StreamableHttpClientTransportConfig::with_uri(
        session.client.mcp_url(conn).as_str().to_owned(),
    )
    .auth_header(bearer.0);
    let transport = StreamableHttpClientTransport::from_config(config);
    client_info()
        .serve(transport)
        .await
        .map_err(|e| OpenError::Initialize(Box::new(e)))
}

/// What this client says in `initialize`. Pins the protocol version: rmcp's
/// default is a version with no `initialize`, which some servers refuse
/// instead of negotiating down (as `mcp_toolset::client_info` notes).
fn client_info() -> ClientConfig {
    ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new(CLIENT_NAME, env!("CARGO_PKG_VERSION")),
    )
    .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE)
}

/// `tools/list`, every page.
pub(crate) async fn tools(client: &McpClient) -> Result<Vec<Tool>, ServiceError> {
    client.list_all_tools().await
}

/// `tools/call`.
pub(crate) async fn call(
    client: &McpClient,
    tool: &str,
    arguments: JsonObject,
) -> Result<CallToolResult, ServiceError> {
    client
        .call_tool(CallToolRequestParams::new(tool.to_owned()).with_arguments(arguments))
        .await
}

pub(crate) async fn run(session: &Session, args: McpArgs) -> Result<(), Report> {
    let client = open(session, &ConnectionId(args.conn))
        .await
        .map_err(|e| report!("{e}"))?;
    let result = match args.action {
        McpAction::Tools => tools(&client)
            .await
            .map_err(|e| report!("tools/list failed: {e}"))
            .map(|tools| {
                for tool in tools {
                    let about = tool
                        .description
                        .as_deref()
                        .and_then(|d| d.lines().next())
                        .unwrap_or_default();
                    println!("{}\t{about}", tool.name);
                }
            }),
        McpAction::Call { tool, arguments } => {
            let arguments: JsonObject = serde_json::from_str(&arguments)
                .map_err(|_| report!("the arguments must be a JSON object"))?;
            match call(&client, &tool, arguments).await {
                Ok(result) => print_json(&result),
                Err(e) => Err(report!("tools/call failed: {e}")),
            }
        }
    };
    let _ = client.cancel().await;
    result
}
