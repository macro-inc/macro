//! The native source's rows and settings.

mod aes_key;
mod oauth_client_metadata;
mod server;

pub use aes_key::AesKey;
pub use macro_user_id::user_id::MacroUserIdStr;
pub use mcp_toolset::McpServer;
pub use oauth_client_metadata::OAuthClientMetadata;
pub use rmcp::transport::auth::StoredCredentials;
pub use server::{McpServerRecord, dial_with_bearer};

/// GitHub's hosted MCP server. A user's Macro GitHub account link authorizes
/// it; see `source_native`.
pub const GITHUB_MCP_SERVER_URL: &str = "https://api.githubcopilot.com/mcp";

/// Whether `url` is GitHub's MCP server, whose rows belong to the account
/// link source.
pub fn is_github(url: &integrations_core::models::ServerUrl) -> bool {
    integrations_core::models::ServerUrl::parse(GITHUB_MCP_SERVER_URL)
        .is_ok_and(|github| github == *url)
}
