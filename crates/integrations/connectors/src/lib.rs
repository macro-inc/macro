#![deny(missing_docs)]
//! Facade over the split `connectors` crates, kept so imports such as
//! `connectors::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `connectors_core`: the domain: models, ports and services. No I/O.
//! - `connectors_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `connectors_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

pub use connectors_outbound::composition;

/// The domain: models, ports and services. No I/O (`connectors_core`).
pub use connectors_core as domain;

/// A fake of the services over in-memory sources, for tests (feature `test-fakes`).
#[cfg(feature = "test-fakes")]
pub use connectors_outbound::fake;

/// The `/connectors` HTTP API, the vendor callback routes, and the agent
/// connector tools.
pub use connectors_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`connectors_outbound`).
pub use connectors_outbound as outbound;

pub use domain::models::{
    AddedBy, AgentAccount, ApiHandle, ApiRequest, ApiResponse, ClosedConnections, ConnectStep,
    Connector, ConnectorId, ConnectorKey, ConnectorsError, InvalidConnectorId, InvalidServerUrl,
    PermitRefused, Result, Selection, ServerUrl, Sought, Status, Upstream,
};
pub use outbound::mcp_runtime::{RmcpRuntime, UserMcpTools};

/// Proof that a connection may be dialed for MCP tools, over rmcp sessions.
pub type McpHandle = domain::models::McpHandle<mcp_toolset::McpServer>;
/// Everything one user has, over rmcp sessions.
pub type McpConnections = domain::models::McpConnections<mcp_toolset::McpServer>;
/// Proof that a session's scope allows a destination, over rmcp sessions.
pub type Permitted<'a> = domain::models::Permitted<'a, mcp_toolset::McpServer>;
/// The connection services over every source, dialing with rmcp.
pub type Connectors = domain::service::Connectors<RmcpRuntime>;

/// The crate's exported service: the three traits and [`Connectors`], their
/// one implementation. Also re-exported at the crate root.
pub mod service {
    pub use super::Connectors;
    pub use connectors_core::service::{
        ApiConnectionsService, ConnectionManagementService, McpConnectionsService,
    };
}

pub use service::{ApiConnectionsService, ConnectionManagementService, McpConnectionsService};

/// Address-guarded HTTP for traffic to user-chosen servers: the egress
/// proxy's forwarders refuse the same addresses the connectors do.
pub use outbound::guarded_http;
