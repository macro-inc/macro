//! The connector tools' request and response types, which agents and Code
//! Mode exchange. Declared here so a domain core can name them; the tools that
//! run them are in `connectors_inbound`, which re-exports each at its old path.

use crate::discovery::{AppDetails, CatalogApp};
use crate::models::{Connector, ServerUrl, Status};
use ai_tool_annotations::{ToolAnnotated, ToolAnnotations};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a user stands with an app or server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConnectorStatus {
    /// Usable.
    Connected,
    /// The user turned it off.
    Disabled,
    /// Held, but its grant no longer works: connect it again.
    NeedsReauth,
    /// Not usable: never connected, or connected in a way that no longer
    /// counts. Connect it.
    NotConnected,
}

impl From<Status> for ConnectorStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::Connected => Self::Connected,
            Status::Disabled => Self::Disabled,
            Status::NeedsReauth => Self::NeedsReauth,
            Status::NotConnected => Self::NotConnected,
        }
    }
}

/// Search by app name, then inspect a returned slug before recommending auth.
#[derive(Debug, Serialize, Deserialize, JsonSchema, utoipa::ToSchema)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum DiscoveryRequest {
    /// Find connectable apps by name.
    Search {
        /// App name, e.g. "Notion" or "Linear", not a task description.
        query: String,
    },
    /// Verify capabilities and connection status for one catalog app.
    Inspect {
        /// Exact app slug from search results.
        app_slug: String,
    },
}

/// An advertised action, not a tool loaded into the current turn.
#[derive(Debug, Serialize, JsonSchema, utoipa::ToSchema)]
pub struct ConnectorTool {
    /// Upstream tool name.
    pub name: String,
    /// What the action supports.
    pub description: String,
}

/// A verified app identity from the directory.
#[derive(Debug, Serialize, JsonSchema, utoipa::ToSchema)]
pub struct DiscoveredApp {
    /// Exact identity to inspect or connect.
    pub app_slug: String,
    /// Human-readable app name.
    pub name: String,
    /// Directory description; inspect tools to verify specific capabilities.
    pub description: Option<String>,
}

impl From<CatalogApp> for DiscoveredApp {
    fn from(app: CatalogApp) -> Self {
        Self {
            app_slug: app.id.as_str().to_owned(),
            name: app.name,
            description: app.description,
        }
    }
}

/// Discovery results never execute tools or change connections.
#[derive(Debug, Serialize, JsonSchema, utoipa::ToSchema)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum DiscoveryResult {
    /// Candidate apps; none has had its capabilities verified yet.
    Search {
        /// Matching apps.
        apps: Vec<DiscoveredApp>,
        /// Narrow the app name if this is true.
        more_results: bool,
    },
    /// Verified identity, capabilities and this caller's connection status.
    Inspect {
        /// App from the directory.
        app: DiscoveredApp,
        /// Whether this caller's connection to the app is usable now.
        connected: bool,
        /// Advertised tools. Use SearchTools after connecting to load them.
        tools: Vec<ConnectorTool>,
        /// True when some advertised tools were omitted.
        tools_truncated: bool,
    },
}

impl From<AppDetails> for DiscoveryResult {
    fn from(details: AppDetails) -> Self {
        Self::Inspect {
            app: details.app.into(),
            connected: details.status == Status::Connected,
            tools: details
                .tools
                .into_iter()
                .map(|tool| ConnectorTool {
                    name: tool.name,
                    description: tool.description,
                })
                .collect(),
            tools_truncated: details.tools_truncated,
        }
    }
}

/// The `<m-connect-app>` markup an agent copies into its reply to give the
/// user a button that connects the app. `for_import` (from an importer that
/// found the app not connected) connects the surface its importer reads,
/// which some apps connect apart from their tools (Notion's REST API).
pub fn connect_markup(app_slug: &str, name: &str, for_import: bool) -> String {
    let payload = if for_import {
        serde_json::json!({"appSlug": app_slug, "name": name, "surface": "import"})
    } else {
        serde_json::json!({"appSlug": app_slug, "name": name})
    };
    format!("<m-connect-app>{payload}</m-connect-app>")
}

/// Discovery metadata and optional markup for a user-controlled auth flow.
#[derive(Debug, Serialize, JsonSchema, utoipa::ToSchema)]
pub struct DiscoverConnectorsResponse {
    /// Catalog or capability results.
    pub result: DiscoveryResult,
    /// Include verbatim only if an advertised tool supports the requested task.
    pub connect_markup: Option<String>,
}

impl From<DiscoveryResult> for DiscoverConnectorsResponse {
    /// Offer connect markup only for an unconnected app whose inspected tools
    /// could do something.
    fn from(result: DiscoveryResult) -> Self {
        let connect_markup = match &result {
            DiscoveryResult::Inspect {
                app,
                connected: false,
                tools,
                ..
            } if !tools.is_empty() => Some(connect_markup(&app.app_slug, &app.name, false)),
            _ => None,
        };

        Self {
            result,
            connect_markup,
        }
    }
}

/// Add a custom MCP server to the user's connections.
#[derive(Debug, Clone, Deserialize, JsonSchema, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(
    title = "ConnectMcpServer",
    description = "Add a remote MCP server to the current user's connections by its URL, so their agents and chats can use its tools. Use when the user asks to connect, add, or install an MCP server they give you the URL of, or one whose official remote MCP URL you are sure of; never guess a URL. Most servers need the user to sign in afterwards: when the result says so, tell them to open Settings → Connections and click Connect next to the server. Its tools are available in new conversations once connected. A URL the user already has is left as it is."
)]
pub struct ConnectMcpServer {
    /// The server's URL.
    #[schemars(
        description = "The MCP server's streamable HTTP URL, e.g. `https://mcp.linear.app/mcp`. Must be https on a public host."
    )]
    pub url: String,
    /// Display name for the server.
    #[schemars(
        description = "Short display name for the server, e.g. `Linear`. Its tools are listed under this name."
    )]
    pub server_name: String,
}

impl ToolAnnotated for ConnectMcpServer {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::destructive("Connect MCP server");
}

/// Response from [`ConnectMcpServer`].
#[derive(Debug, Serialize, JsonSchema, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectMcpServerResponse {
    /// The server's URL, normalized.
    pub url: String,
    /// The connector's display name.
    pub server_name: String,
    /// Where the user stands with it.
    pub status: ConnectorStatus,
    /// Whether its tools are turned on.
    pub enabled: bool,
    /// What happened and what the user still has to do.
    pub summary: String,
}

impl ConnectMcpServerResponse {
    /// The answer for `connector`, just added at `url`.
    pub fn new(url: &ServerUrl, connector: &Connector) -> Self {
        let name = connector.name();
        let summary = match connector.status() {
            Status::Connected => format!(
                "{name} is in the user's connections, and its tools are available in new conversations. If it needs a sign-in, the user must open Settings → Connections and click Connect next to {name}."
            ),
            Status::Disabled => format!(
                "{name} is in the user's connections but turned off. The user can enable it in Settings → Connections."
            ),
            Status::NeedsReauth | Status::NotConnected => format!(
                "{name} is added but not signed in. The user must open Settings → Connections and click Connect next to {name}."
            ),
        };

        Self {
            url: url.as_str().to_owned(),
            server_name: name.to_owned(),
            status: connector.status().into(),
            enabled: connector.status() != Status::Disabled,
            summary,
        }
    }
}
