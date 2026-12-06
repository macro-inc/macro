//! The customer-key routes metering tells apart, named once for the
//! contexts that register them and the meter that classifies them.

/// Starts a connect session.
pub const CONNECT_SESSIONS_ROUTE: &str = "/v1/connect-sessions";
/// Exports a user's token for an app.
pub const TOKEN_ROUTE: &str = "/v1/users/{external_user_id}/connections/{app_id}/token";
/// The MCP gateway, for a user's connection to an app.
pub const MCP_ROUTE: &str = "/v1/users/{external_user_id}/mcp/{app_id}";
