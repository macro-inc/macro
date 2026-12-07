//! The connector service: the core's pipelines behind every inbound port.
//!
//! Stub. Every port method is `todo!()`, so the suites in `connector_testkit`
//! compile against the real shape and fail until the pipelines land.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use url::Url;

use crate::model::{
    Body, ConnectOptions, ConnectSession, ConnectTarget, Connection, ConnectionId, Input,
    MacroUserId, Provider, ProviderId, Result, Screen, SessionId, SessionOutcome,
};
use crate::ports::inbound::{Connect, Connections, HostedFlow, Housekeeping, Proxy};
use crate::ports::outbound::{
    Audit, ClientRegistry, Clock, ConnectionRepo, Events, Ids, RefreshLock, Secrets, SessionRepo,
    Transport, Vault,
};
use crate::provider::Catalog;

/// Every outbound port the service drives. `MacroTokens` is the edge's, not the core's.
#[derive(Clone)]
pub struct Ports {
    pub http: Arc<dyn Transport>,
    pub connections: Arc<dyn ConnectionRepo>,
    pub sessions: Arc<dyn SessionRepo>,
    pub vault: Arc<dyn Vault>,
    pub secrets: Arc<dyn Secrets>,
    pub clients: Arc<dyn ClientRegistry>,
    pub refresh_lock: Arc<dyn RefreshLock>,
    pub events: Arc<dyn Events>,
    pub audit: Arc<dyn Audit>,
    pub clock: Arc<dyn Clock>,
    pub ids: Arc<dyn Ids>,
}

/// One deployment's settings.
#[derive(Clone, Debug)]
pub struct ServiceConfig {
    /// The service's public origin, e.g. `https://connect.macro.com`. The hosted
    /// page (`/connect/{session}`), the OAuth callback (`/v1/oauth/callback`)
    /// and the Client ID Metadata Document (`/v1/oauth/client-metadata.json`)
    /// live under it; vendors hold those URLs byte for byte.
    pub public_origin: Url,
    /// Other public hosts the same deployment answers on. Dev serves both
    /// `connect.dev.macro.com` and the legacy `connect-dev.macro.com`, and
    /// some vendors hold the legacy callback.
    pub alias_origins: Vec<AliasOrigin>,
    /// Origins `ConnectOptions::callback_url` may use: Macro's web app.
    pub callback_origins: Vec<Url>,
    /// How long a connect session stays usable.
    pub session_ttl_secs: u64,
    /// A token expiring within this is refreshed before the call.
    pub refresh_early_secs: u64,
}

/// Another public host of the same deployment.
#[derive(Clone, Debug)]
pub struct AliasOrigin {
    /// e.g. `https://connect-dev.macro.com`.
    pub origin: Url,
    /// Providers whose registered OAuth callback (`redirect_uri`) is
    /// `{origin}/v1/oauth/callback` instead of the public origin's (dev's
    /// slack and dialpad).
    pub callback_for: Vec<ProviderId>,
}

impl ServiceConfig {
    /// One public origin, no aliases; ten-minute sessions; refresh two minutes early.
    pub fn new(public_origin: Url, callback_origins: Vec<Url>) -> Self {
        ServiceConfig {
            public_origin,
            alias_origins: Vec::new(),
            callback_origins,
            session_ttl_secs: 600,
            refresh_early_secs: 120,
        }
    }
}

/// The core. Implements every inbound port over the outbound ports and a catalog.
pub struct ConnectorService {
    ports: Ports,
    catalog: Arc<dyn Catalog>,
    config: ServiceConfig,
}

impl ConnectorService {
    pub fn new(ports: Ports, catalog: Arc<dyn Catalog>, config: ServiceConfig) -> Self {
        ConnectorService {
            ports,
            catalog,
            config,
        }
    }

    /// The Client ID Metadata Document the edge serves at
    /// `https://{host}/v1/oauth/client-metadata.json`, byte for byte, for
    /// `host` (the request's `Host`: the public origin's or an alias's). Its
    /// URL is the service's client ID at every authorization server that
    /// supports CIMD, so each host's document names that host. `NotFound` for
    /// a host the deployment doesn't serve. No inbound port carries it yet, so
    /// it is an inherent method.
    pub fn client_metadata_document(&self, host: &str) -> Result<Bytes> {
        let _ = host;
        let _ = (&self.ports, &self.catalog, &self.config);
        todo!("ConnectorService::client_metadata_document")
    }
}

#[async_trait]
impl Connect for ConnectorService {
    async fn providers(&self) -> Result<Vec<Provider>> {
        todo!("Connect::providers")
    }

    async fn begin(
        &self,
        _user: &MacroUserId,
        _target: ConnectTarget,
        _opts: ConnectOptions,
    ) -> Result<ConnectSession> {
        todo!("Connect::begin")
    }

    async fn session(&self, _user: &MacroUserId, _id: &SessionId) -> Result<SessionOutcome> {
        todo!("Connect::session")
    }
}

#[async_trait]
impl Connections for ConnectorService {
    async fn list(&self, _user: &MacroUserId) -> Result<Vec<Connection>> {
        todo!("Connections::list")
    }

    async fn get(&self, _user: &MacroUserId, _id: &ConnectionId) -> Result<Connection> {
        todo!("Connections::get")
    }

    async fn disconnect(&self, _user: &MacroUserId, _id: &ConnectionId) -> Result<()> {
        todo!("Connections::disconnect")
    }
}

#[async_trait]
impl Proxy for ConnectorService {
    async fn call(
        &self,
        _user: &MacroUserId,
        _id: &ConnectionId,
        _req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        todo!("Proxy::call")
    }
}

#[async_trait]
impl HostedFlow for ConnectorService {
    async fn page(&self, _session: &SessionId, _input: Input) -> Result<Screen> {
        todo!("HostedFlow::page")
    }

    async fn callback(&self, _query: BTreeMap<String, String>) -> Result<Screen> {
        todo!("HostedFlow::callback")
    }
}

#[async_trait]
impl Housekeeping for ConnectorService {
    async fn refresh_due(&self, _horizon_secs: u64, _limit: usize) -> Result<usize> {
        todo!("Housekeeping::refresh_due")
    }

    async fn expire_sessions(&self) -> Result<usize> {
        todo!("Housekeeping::expire_sessions")
    }
}
