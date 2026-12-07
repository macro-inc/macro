//! What the suites test: an [`Implementation`] builds the inbound ports
//! ([`Inbound`]) on an [`Env`]. [`InProcess`] is the core itself; another
//! crate plugs in its own (the HTTP edge driven through its routers) and
//! expands the same suites for it (see [`crate::suites`]).
//!
//! To plug one in: implement [`Implementation::build`] on exactly the
//! environment's fakes ([`Env::ports`], [`Env::catalog_env`],
//! [`Env::defs`], `env.config`, and `env.tokens` for Macro's auth), with a
//! [`ClientMetadata`] serving the CIMD document by host and partition
//! ([`World::build`](super::World::build) asks it for every served document
//! up front, since `FakeVendor`'s fetch is synchronous). Then
//! `connector_testkit::service_suites!(MyImpl::new())` in a test binary
//! (with `tokio`'s `macros` and `rt-multi-thread`). `connector_e2e` does
//! this for the HTTP edge.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use connector_core::catalog::DefinitionCatalog;
use connector_core::model::{
    Body, Caller, ConnectOptions, ConnectSession, ConnectTarget, Connection, ConnectionId, Input,
    MacroUserId, Provider, Result, Screen, SessionId, SessionOutcome,
};
use connector_core::ports::inbound::{Connect, Connections, HostedFlow, Housekeeping, Proxy};
use connector_core::service::ConnectorService;

use super::Env;

/// The Client ID Metadata Document, by host and partition. No inbound port
/// carries it (the core serves it from an inherent method, the edge from a
/// route), so the testkit asks it through this.
///
/// `#[async_trait]`: held as `Arc<dyn ClientMetadata>`.
#[async_trait]
pub trait ClientMetadata: Send + Sync {
    /// The document served on public host `host`: `None` is the shared one
    /// at `/v1/oauth/client-metadata.json`, `Some(p)` the partitioned one at
    /// `/v1/oauth/clients/{p}/client-metadata.json`. `NotFound` for a host
    /// the deployment doesn't serve or a partition it doesn't have.
    async fn document(&self, host: &str, partition: Option<&str>) -> Result<Bytes>;
}

/// The implementation under test, as the inbound ports a suite drives.
/// Implements every inbound trait by delegating to its field, so suites
/// call `world.service.get(..)` whatever is behind it.
#[derive(Clone)]
pub struct Inbound {
    /// Connecting an app.
    pub connect: Arc<dyn Connect>,
    /// Seeing and removing connections.
    pub connections: Arc<dyn Connections>,
    /// Calling a connected app.
    pub proxy: Arc<dyn Proxy>,
    /// The hosted connect page and the OAuth callback.
    pub hosted: Arc<dyn HostedFlow>,
    /// Background work.
    pub housekeeping: Arc<dyn Housekeeping>,
    /// The Client ID Metadata Document.
    pub metadata: Arc<dyn ClientMetadata>,
}

impl Inbound {
    /// Every port served by one value that implements them all.
    pub fn of<T>(service: Arc<T>) -> Inbound
    where
        T: Connect + Connections + Proxy + HostedFlow + Housekeeping + ClientMetadata + 'static,
    {
        Inbound {
            connect: service.clone(),
            connections: service.clone(),
            proxy: service.clone(),
            hosted: service.clone(),
            housekeeping: service.clone(),
            metadata: service,
        }
    }

    /// [`ClientMetadata::document`].
    pub async fn client_metadata_document(
        &self,
        host: &str,
        partition: Option<&str>,
    ) -> Result<Bytes> {
        self.metadata.document(host, partition).await
    }
}

/// Builds the implementation under test on an environment.
///
/// It must run on exactly the environment's outbound fakes
/// ([`Env::ports`], [`Env::catalog_env`]), definitions ([`Env::defs`]) and
/// config ([`Env::config`]): suites observe through those fakes and assume
/// those settings.
///
/// `#[async_trait]`: suites take it as `&dyn Implementation`.
#[async_trait]
pub trait Implementation: Send + Sync {
    /// The inbound ports, built on `env`.
    async fn build(&self, env: &Env) -> Inbound;
}

/// The core in process: `ConnectorService` on a `DefinitionCatalog` of the
/// environment's definitions. The only place the suites' code names
/// either.
#[derive(Clone, Copy, Debug, Default)]
pub struct InProcess;

impl InProcess {
    /// The catalog [`InProcess`] runs on, built the same way, for
    /// implementation-specific checks (`DefinitionCatalog::check`).
    pub fn catalog(env: &Env) -> DefinitionCatalog {
        DefinitionCatalog::new(env.defs(), env.catalog_env())
    }
}

#[async_trait]
impl Implementation for InProcess {
    async fn build(&self, env: &Env) -> Inbound {
        let catalog = Arc::new(InProcess::catalog(env));
        let service = Arc::new(ConnectorService::new(
            env.ports(),
            catalog,
            env.config.clone(),
        ));
        Inbound {
            connect: service.clone(),
            connections: service.clone(),
            proxy: service.clone(),
            hosted: service.clone(),
            housekeeping: service.clone(),
            metadata: Arc::new(Documents(service)),
        }
    }
}

/// `ConnectorService`'s inherent CIMD method as [`ClientMetadata`].
struct Documents(Arc<ConnectorService>);

#[async_trait]
impl ClientMetadata for Documents {
    async fn document(&self, host: &str, partition: Option<&str>) -> Result<Bytes> {
        self.0.client_metadata_document(host, partition)
    }
}

#[async_trait]
impl Connect for Inbound {
    async fn providers(&self) -> Result<Vec<Provider>> {
        self.connect.providers().await
    }
    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> Result<ConnectSession> {
        self.connect.begin(user, target, opts).await
    }
    async fn session(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        self.connect.session(user, id).await
    }
    async fn confirm(&self, user: &MacroUserId, id: &SessionId, code: &str) -> Result<Connection> {
        self.connect.confirm(user, id, code).await
    }
}

#[async_trait]
impl Connections for Inbound {
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        self.connections.list(user).await
    }
    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<Connection> {
        self.connections.get(user, id).await
    }
    async fn disconnect(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
    ) -> Result<connector_core::model::RevokeOutcome> {
        self.connections.disconnect(user, id).await
    }
}

#[async_trait]
impl Proxy for Inbound {
    async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        self.proxy.call(user, id, req).await
    }
    async fn call_as(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        self.proxy.call_as(caller, id, req).await
    }
}

#[async_trait]
impl HostedFlow for Inbound {
    async fn page(&self, session: &SessionId, input: Input) -> Result<Screen> {
        self.hosted.page(session, input).await
    }
    async fn callback(&self, query: BTreeMap<String, String>) -> Result<Screen> {
        self.hosted.callback(query).await
    }
}

#[async_trait]
impl Housekeeping for Inbound {
    async fn refresh_due(&self, horizon_secs: u64, limit: usize) -> Result<usize> {
        self.housekeeping.refresh_due(horizon_secs, limit).await
    }
    async fn expire_sessions(&self) -> Result<usize> {
        self.housekeeping.expire_sessions().await
    }
}
