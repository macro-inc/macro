//! The services over the real connector service source, backed by whatever
//! answers the service's inbound ports: in tests, the service's own core
//! in-process (`connector_testkit`'s `World`), so a consumer's test runs the
//! path production runs, from `connector_connections` through the proxy to
//! a simulated vendor.

use super::{Connectors, FakeConnectorServiceFlag, FakeOverlays};
use crate::connector_connections::ConnectorConnectionsRepo;
use crate::connector_service::{ConnectorServiceSettings, ConnectorServiceSource};
use connector_core::ports::inbound::{Connect, Connections, Proxy};
use connectors_core::catalog::Overlays;
use connectors_core::ports::Source;
use connectors_core::tokens::{ConnectorToken, ConnectorTokens, TokenSubject};
use mcp_toolset::McpServer;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Arc;
use url::Url;

/// Where the service's private API would be; only MCP sessions dial it.
const SERVICE_URL: &str = "http://connector.internal.example:18081";

/// Hands out one fixed connector token: the in-process service verifies none.
struct FixedTokens;

#[async_trait::async_trait]
impl ConnectorTokens for FixedTokens {
    async fn token(&self, _subject: &TokenSubject) -> Result<ConnectorToken, rootcause::Report> {
        Ok(ConnectorToken::new("fake-connector-token".to_owned()))
    }
}

/// The services with the connector service as their only source, over
/// `service`'s inbound ports and indexed in `pool`'s `connector_connections`,
/// with its rollout on for everyone and no overlays. Hosted flows end at
/// `app_origin`'s callback, which the service must accept.
pub fn over_connector_service<S>(service: Arc<S>, pool: PgPool, app_origin: Url) -> Connectors
where
    S: Connect + Connections + Proxy + 'static,
{
    let settings = ConnectorServiceSettings {
        service_url: Url::parse(SERVICE_URL).unwrap_or_else(|error| panic!("fake set-up: {error}")),
        app_origin,
        callback_origin: None,
    };
    let source = ConnectorServiceSource::new(
        service,
        Arc::new(FixedTokens),
        ConnectorConnectionsRepo::new(pool),
        settings,
        reqwest::Client::new(),
    );
    let sources: Vec<Arc<dyn Source<McpServer>>> = vec![Arc::new(source)];
    Connectors::new(
        sources,
        None,
        FakeConnectorServiceFlag(HashMap::new()),
        FakeOverlays(Overlays::new(Vec::new())),
    )
}
