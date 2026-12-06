//! Connect's own MCP servers over HTTP: the API connectors the gateway hands
//! requests to.

mod mcp_server;

pub use mcp_server::{ApiConnectorsState, slack_tool_title};
