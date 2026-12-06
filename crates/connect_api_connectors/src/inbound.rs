//! Connect's own MCP servers over HTTP, the API connectors the gateway hands
//! requests to, and the disconnect pages a Slack Home links to.

mod mcp_server;
mod slack_home;

pub use mcp_server::{ApiConnectorsState, slack_tool_title};
pub use slack_home::{SlackHomeState, slack_home_router};
