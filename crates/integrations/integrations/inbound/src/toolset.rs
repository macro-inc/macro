//! The agent tools for connectors: discovering apps the user could connect
//! (`DiscoverConnectors`), and adding a server by URL (`ConnectMcpServer`).
//!
//! Both answer through the services, so "connected" means what it means to
//! chat and agents: the status the connection rules decide.

use crate::outage::{AppOperation, app_outage_message};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations,
    ToolCallError, ToolResult,
};
use async_trait::async_trait;
use integrations_core::discovery::ConnectorCatalogService;
use integrations_core::models::{AddedBy, ConnectorId, ConnectorsError, ServerUrl};
use integrations_core::service::ConnectionManagementService;
use macro_user_id::user_id::MacroUserIdStr;
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

pub use integrations_core::tools::{
    ConnectMcpServer, ConnectMcpServerResponse, ConnectorTool, DiscoverConnectorsResponse,
    DiscoveredApp, DiscoveryRequest, DiscoveryResult,
};

#[cfg(test)]
mod test;

/// How many apps a discovery search lists.
const SEARCH_PAGE_SIZE: u32 = 10;

/// What the connector tools run on.
///
/// The services are optional because the tool schemas ship with the shared
/// chat toolset while only some hosts build the services. Where they are
/// absent, calls fail with a clear error.
pub struct ConnectorToolContext<S, C> {
    connectors: Option<Arc<S>>,
    catalog: Option<Arc<C>>,
}

impl<S, C> Clone for ConnectorToolContext<S, C> {
    fn clone(&self) -> Self {
        Self {
            connectors: self.connectors.clone(),
            catalog: self.catalog.clone(),
        }
    }
}

impl<S, C> ConnectorToolContext<S, C> {
    /// Tools over the connection services and the catalog.
    pub fn wired(connectors: S, catalog: C) -> Self {
        Self {
            connectors: Some(Arc::new(connectors)),
            catalog: Some(Arc::new(catalog)),
        }
    }

    /// No services: every call fails with a clear error.
    pub fn unwired() -> Self {
        Self {
            connectors: None,
            catalog: None,
        }
    }

    fn connectors(&self) -> Result<&S, ConnectorToolError> {
        self.connectors
            .as_deref()
            .ok_or_else(|| ConnectorToolError::Unavailable {
                description: "Connecting MCP servers is not available here.".to_owned(),
                cause: anyhow::anyhow!("connection services not wired into this host"),
            })
    }

    fn catalog(&self) -> Result<&C, ConnectorToolError> {
        self.catalog
            .as_deref()
            .ok_or_else(|| ConnectorToolError::Unavailable {
                description: "Connector discovery is not configured on this deployment".to_owned(),
                cause: anyhow::anyhow!("connector catalog not wired into this host"),
            })
    }
}

/// Why a connector tool did not answer, kept apart so a host that is not an
/// agent loop (code mode's HTTP routes) can answer a refusal as the caller's
/// mistake and an outage as its own.
#[derive(Debug, thiserror::Error)]
pub enum ConnectorToolError {
    /// The request was refused: arguments the caller can change, an app the
    /// catalog does not have, a server an agent may not add.
    #[error("{0}")]
    Refused(String),
    /// The services are not wired into this host, or a store or vendor
    /// failed.
    #[error("{description}")]
    Unavailable {
        /// What the caller is told.
        description: String,
        /// What went wrong, for diagnostics only.
        cause: anyhow::Error,
    },
}

impl From<ConnectorToolError> for ToolCallError {
    fn from(error: ConnectorToolError) -> Self {
        match error {
            ConnectorToolError::Refused(description) => ToolCallError {
                internal_error: anyhow::anyhow!("connector tool refused: {description}"),
                description,
            },
            ConnectorToolError::Unavailable { description, cause } => ToolCallError {
                description,
                internal_error: cause,
            },
        }
    }
}

/// Both connector tools.
pub fn connector_toolset<S, C>() -> AsyncToolCollection<ConnectorToolContext<S, C>>
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
{
    AsyncToolCollection::new()
        .add_tool::<DiscoverConnectors, ConnectorToolContext<S, C>>()
        .add_tool::<ConnectMcpServer, ConnectorToolContext<S, C>>()
}

/// A service failure as a tool error: refusals the agent can act on keep
/// their message; anything else is a plain failure.
fn tool_error(error: ConnectorsError, failure: &str) -> ConnectorToolError {
    app_tool_error(error, failure, None)
}

/// [`tool_error`] for a call about `app`: an outage names the app.
fn app_tool_error(
    error: ConnectorsError,
    failure: &str,
    app: Option<&ConnectorId>,
) -> ConnectorToolError {
    match error {
        ConnectorsError::Internal(report) => ConnectorToolError::Unavailable {
            description: failure.to_owned(),
            cause: anyhow::anyhow!("{report:?}"),
        },
        ConnectorsError::Upstream { error, report } => ConnectorToolError::Unavailable {
            description: format!(
                "{failure} {}",
                match app {
                    Some(app) => app_outage_message(&error, app, AppOperation::Inspect),
                    None => error.body().message,
                }
            ),
            cause: anyhow::anyhow!("{report:?}"),
        },
        refusal => ConnectorToolError::Refused(refusal.to_string()),
    }
}

// -- DiscoverConnectors ------------------------------------------------------

/// Discover apps when the current tools cannot perform the user's task.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(
    title = "DiscoverConnectors",
    description = "Find an integration when an external app is missing or a workflow requires an unconnected account, including native import tools that need a connector. Use SearchTools for available actions. Search by app name, then inspect a returned app_slug to see its actual tools and connection status. Only recommend connecting if an advertised tool supports the task; an app's name alone is not evidence. Inspection does not load or execute tools. If suitable and unconnected, include the returned connect_markup in your reply and explain what connecting enables. After connection, use SearchTools again in the same agent session to load and call the new tools."
)]
pub struct DiscoverConnectors {
    /// Search for an app, or inspect a catalog result's actual capabilities.
    pub request: DiscoveryRequest,
}

impl ToolAnnotated for DiscoverConnectors {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Discover connectors");
}

/// An inspection of a slug the catalog does not have.
fn unknown_app() -> ConnectorToolError {
    ConnectorToolError::Refused(
        "No connectable app has that slug; search the catalog first".to_owned(),
    )
}

impl DiscoverConnectors {
    /// Search or inspect the catalog for `user`.
    pub async fn run<S, C>(
        &self,
        context: &ConnectorToolContext<S, C>,
        user: &MacroUserIdStr<'static>,
    ) -> Result<DiscoverConnectorsResponse, ConnectorToolError>
    where
        C: ConnectorCatalogService,
    {
        let catalog = context.catalog()?;
        let result = match &self.request {
            DiscoveryRequest::Search { query } => {
                if query.trim().is_empty() {
                    return Err(ConnectorToolError::Refused(
                        "Search for an app name, such as Linear".to_owned(),
                    ));
                }
                let page = catalog
                    .search(user, Some(query), None, Some(SEARCH_PAGE_SIZE))
                    .await
                    .map_err(|error| tool_error(error, "Could not search the catalog."))?;
                // An app that cannot be connected now is no answer to an
                // agent looking for one.
                DiscoveryResult::Search {
                    apps: page
                        .apps
                        .into_iter()
                        .filter(|app| app.availability.is_available())
                        .map(DiscoveredApp::from)
                        .collect(),
                    more_results: page.next_cursor.is_some(),
                }
            }
            DiscoveryRequest::Inspect { app_slug } => {
                let app = ConnectorId::from_legacy(app_slug).map_err(|_| unknown_app())?;
                catalog
                    .inspect(user, &app)
                    .await
                    .map_err(|error| {
                        app_tool_error(error, "Could not inspect the app.", Some(&app))
                    })?
                    .ok_or_else(unknown_app)?
                    .into()
            }
        };

        Ok(DiscoverConnectorsResponse::from(result))
    }
}

#[async_trait]
impl<S, C> AsyncTool<ConnectorToolContext<S, C>> for DiscoverConnectors
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
{
    type Output = DiscoverConnectorsResponse;

    async fn call(
        &self,
        context: ServiceContext<ConnectorToolContext<S, C>>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        Ok(self.run(&context.0, &request.user_id).await?)
    }
}

// -- ConnectMcpServer --------------------------------------------------------

/// Run [`ConnectMcpServer`]: add the server to `user`'s connections. A free
/// function because the request type is declared in `integrations_core`.
pub async fn connect_mcp_server<S, C>(
    server: &ConnectMcpServer,
    context: &ConnectorToolContext<S, C>,
    user: &MacroUserIdStr<'static>,
) -> Result<ConnectMcpServerResponse, ConnectorToolError>
where
    S: ConnectionManagementService,
{
    let connectors = context.connectors()?;
    let url = ServerUrl::parse(&server.url)
        .map_err(|error| ConnectorToolError::Refused(error.to_string()))?;
    let connector = connectors
        .add_server(user, url.clone(), &server.server_name, AddedBy::Agent, None)
        .await
        .map_err(|error| tool_error(error, "Could not save the MCP server."))?;

    Ok(ConnectMcpServerResponse::new(&url, &connector))
}

#[async_trait]
impl<S, C> AsyncTool<ConnectorToolContext<S, C>> for ConnectMcpServer
where
    S: ConnectionManagementService,
    C: ConnectorCatalogService,
{
    type Output = ConnectMcpServerResponse;

    async fn call(
        &self,
        context: ServiceContext<ConnectorToolContext<S, C>>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        Ok(connect_mcp_server(self, &context.0, &request.user_id).await?)
    }
}
