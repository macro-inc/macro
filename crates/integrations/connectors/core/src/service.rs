//! The three services other crates use, and [`Connectors`], the one
//! implementation of all three. They are the only way in: no other crate can
//! read a source's store, the overlay table or the flag, or build a handle by
//! hand.

use crate::catalog::{Overlays, ServiceSupport};
use crate::models::{
    AddedBy, ApiBytesResponse, ApiHandle, ApiRequest, ApiResponse, ClosedConnections,
    ClosingAccount, Completed, ConnectCompletion, ConnectStep, ConnectSurface, ConnectingFor,
    Connector, ConnectorId, ConnectorKey, ConnectorsError, McpConnections, McpHandle, Permitted,
    Result, Revocation, ServerUrl, Sought, Status, Surfaces, Upstream,
};
use crate::ports::{
    ConnectorServiceFlagReader, DialedServer, McpRuntime, OverlayCatalog, ServerDirectory, Source,
    SourceConnection, SourceKind, SourceRefusal,
};
use crate::resolve::{self, ConnectorServiceFlag, Resolution};
use crate::tokens::CallContext;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::marker::PhantomData;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// MCP access to a user's connections.
pub trait McpConnectionsService: Send + Sync + 'static {
    /// The live session a dial opens (the MCP client's, outside the core).
    type Server: Send + Sync + 'static;
    /// The tools [`Self::toolset`] builds (outside the core).
    type Tools: Send;

    /// Everything this user has, already decided by the rules.
    fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<McpConnections<Self::Server>>> + Send;

    /// [`Self::connections`] for a caller that wants one app or server and
    /// asks on every request: reads only the sources whose connections can
    /// count for `sought`. The answer holds everything `sought` names, and
    /// may leave out anything else.
    fn connections_to(
        &self,
        user: &MacroUserIdStr<'static>,
        sought: Sought<'_>,
    ) -> impl Future<Output = Result<McpConnections<Self::Server>>> + Send;

    /// Tools for in-process agents. A connection that fails to dial is left
    /// out, not an error.
    fn toolset(
        &self,
        connections: &[McpHandle<Self::Server>],
    ) -> impl Future<Output = Self::Tools> + Send;

    /// The upstream call for the sandbox proxy. Takes proof the session may
    /// reach a connection the user can use, and the agent, session and
    /// routine the call is part of.
    fn upstream(
        &self,
        permitted: Permitted<'_, Self::Server>,
        context: &CallContext,
    ) -> impl Future<Output = Result<Upstream>> + Send;
}

/// API access to connected apps.
pub trait ApiConnectionsService: Send + Sync + 'static {
    /// This user's API access to one app, if their connection provides it.
    fn connection(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> impl Future<Output = Result<Option<ApiHandle>>> + Send;

    /// Whether connecting `app` could give this user API access at all: the
    /// source that counts for them reads its REST API. `false` means the app
    /// is not available to API callers (importers) for this user, connected
    /// or not; a [`Self::connection`] of `None` then means "not available",
    /// not "connect it".
    fn provides_api(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Every user with API access to an app. Granola's background sync uses
    /// this, and stops the sync of anyone left out, so the answer never
    /// leaves out a user it could not resolve: the call fails instead, and
    /// the caller retries. Only a source that lists the user as holding the
    /// app (or the flag, or the connector service's catalog) can fail it; any other source
    /// being down does not.
    fn holders(&self, app: &ConnectorId) -> impl Future<Output = Result<Vec<ApiHandle>>> + Send;

    /// Call the app's API through a connection.
    fn call(
        &self,
        connection: &ApiHandle,
        request: ApiRequest,
    ) -> impl Future<Output = Result<ApiResponse>> + Send;

    /// Call the app's API through a connection and keep the answer's body
    /// byte for byte: file downloads and binary exports, which
    /// [`call`](Self::call) would decode as text. No more than `limit` bytes
    /// of the body are read; a longer one is
    /// [`over_limit`](ApiBytesResponse::over_limit). A connection whose
    /// source cannot carry raw bodies fails.
    fn call_bytes(
        &self,
        connection: &ApiHandle,
        request: ApiRequest,
        limit: u64,
    ) -> impl Future<Output = Result<ApiBytesResponse>> + Send;
}

/// Listing, connecting and changing a user's connections.
pub trait ConnectionManagementService: Send + Sync + 'static {
    /// What the web shows: each app or URL server with its status.
    fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<Connector>>> + Send;

    /// Whether an app exists in the catalog at all. Agent app pins use this.
    fn connectable(&self, app: &ConnectorId) -> impl Future<Output = Result<bool>> + Send;

    /// Begin connecting an app, or signing in to a server added by URL.
    /// `surface` asks for the provider serving that surface where an app has
    /// two (an import asks for the API); `None` connects the app's default.
    fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        connecting: ConnectingFor,
        surface: Option<ConnectSurface>,
    ) -> impl Future<Output = Result<ConnectStep>> + Send;

    /// Record the connection the user just finished making to an app.
    /// `completion` is what the browser brought back from a hosted flow.
    /// Announces it only when this call made it known.
    fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        completion: Option<ConnectCompletion>,
    ) -> impl Future<Output = Result<Completed<Connector>>> + Send;

    /// Add a server by URL, enabled and not yet signed in to. A URL the user
    /// already has is returned as it stands.
    fn add_server(
        &self,
        user: &MacroUserIdStr<'static>,
        url: ServerUrl,
        name: &str,
        added_by: AddedBy,
    ) -> impl Future<Output = Result<Connector>> + Send;

    /// Turn a connection on or off.
    fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Rename a connection.
    fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        name: &str,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Remove a connection, and say what became of its grant at the app.
    /// Removing GitHub unlinks the account.
    fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> impl Future<Output = Result<Revocation>> + Send;

    /// Remove every connection a closing account holds in every source,
    /// revoking each where its source can, and answer what was removed.
    /// Holding none is not a failure. One that fails to go does not stop the
    /// rest: the answer carries both what went and the failure, and calling
    /// again finishes the job.
    fn remove_all(
        &self,
        account: &ClosingAccount,
    ) -> impl Future<Output = ClosedConnections> + Send;
}

/// How many users [`ApiConnectionsService::holders`] resolves at once.
const HOLDER_RESOLUTIONS_IN_FLIGHT: usize = 8;

/// The connection services over every source, the flag and the overlay
/// table. Cheap to clone; built once per process by `composition`.
///
/// `Runtime` is the MCP client the outbound adapters dial with; the facade
/// names the one it uses.
pub struct Connectors<Runtime: McpRuntime> {
    inner: Arc<Inner<Runtime::Server>>,
    runtime: PhantomData<fn() -> Runtime>,
}

// Written out: a derive would require `Runtime: Clone`; only the `Arc` is cloned.
impl<Runtime: McpRuntime> Clone for Connectors<Runtime> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            runtime: PhantomData,
        }
    }
}

struct Inner<Server: Send + Sync + 'static> {
    /// One source of each kind, at most.
    sources: Vec<Arc<dyn Source<Server>>>,
    /// Where servers added by URL are kept; `None` without the native source.
    servers: Option<Arc<dyn ServerDirectory<Server>>>,
    service_flag: Box<dyn ReadConnectorServiceFlag>,
    overlays: Box<dyn ReadOverlays>,
}

/// [`ConnectorServiceFlagReader`], object-safe (`#[async_trait]`) so [`Connectors`] names no
/// adapter type.
#[async_trait::async_trait]
trait ReadConnectorServiceFlag: Send + Sync {
    async fn read(&self, user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report>;
}

#[async_trait::async_trait]
impl<F: ConnectorServiceFlagReader> ReadConnectorServiceFlag for F {
    async fn read(&self, user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        ConnectorServiceFlagReader::read(self, user).await
    }
}

/// [`OverlayCatalog`], object-safe (`#[async_trait]`) so [`Connectors`] names
/// no adapter type.
#[async_trait::async_trait]
trait ReadOverlays: Send + Sync {
    async fn read(&self) -> Result<Overlays, rootcause::Report>;
}

#[async_trait::async_trait]
impl<O: OverlayCatalog> ReadOverlays for O {
    async fn read(&self) -> Result<Overlays, rootcause::Report> {
        self.overlays().await
    }
}

/// What to do when part of a user's answer cannot be read: one source's
/// listing, or the connector service's catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceOutage<'a> {
    /// Answer without what is down. Safe for tool loading: leaving a source
    /// out only removes connections, and the rules never count a connection
    /// from a source other than the one they name. The connector service's
    /// catalog being unreachable answers as if its rollout were off, as a
    /// failed flag read does (rule 9): its connections are left out and the
    /// rest count as they would without it.
    Skip,
    /// Fail the call: a listing or API lookup must not report "not
    /// connected" because a store was down.
    Fail,
    /// Resolving a candidate from [`ApiConnectionsService::holders`], which
    /// the named sources listed as holding the app: fail when one of them
    /// cannot list, or when the flag or the service's catalog cannot be read,
    /// since any of those can change which connection counts. Answer
    /// without any other source: by its own holder listing it holds no
    /// enabled connection to the app, so leaving it out changes nothing.
    Candidate(&'a [SourceKind]),
}

impl SourceOutage<'_> {
    /// Whether the answer may go on without `kind`'s listing.
    fn skips(self, kind: SourceKind) -> bool {
        match self {
            Self::Skip => true,
            Self::Fail => false,
            Self::Candidate(needed) => !needed.contains(&kind),
        }
    }
}

/// Everything the rules need for one user.
struct Snapshot<Server> {
    service_flag: ConnectorServiceFlag,
    overlays: Overlays,
    service: ServiceSupport,
    connections: Vec<SourceConnection<Server>>,
}

impl<Server> Snapshot<Server> {
    fn resolve(&self, user: &MacroUserIdStr<'static>) -> Resolution<Server> {
        resolve::resolve(
            user,
            self.service_flag,
            &self.overlays,
            &self.service,
            self.connections.clone(),
        )
    }
}

// The source and its key for a connection the user holds.
type HeldConnection<'a, Runtime> = (
    &'a Arc<dyn Source<<Runtime as McpRuntime>::Server>>,
    ConnectorKey,
);

impl<Runtime: McpRuntime> Connectors<Runtime> {
    /// The services over `sources` (at most one of each kind).
    pub fn new(
        sources: Vec<Arc<dyn Source<Runtime::Server>>>,
        servers: Option<Arc<dyn ServerDirectory<Runtime::Server>>>,
        service_flag: impl ConnectorServiceFlagReader,
        overlays: impl OverlayCatalog,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                sources,
                servers,
                service_flag: Box::new(service_flag),
                overlays: Box::new(overlays),
            }),
            runtime: PhantomData,
        }
    }

    fn source(&self, kind: SourceKind) -> Option<&Arc<dyn Source<Runtime::Server>>> {
        self.inner
            .sources
            .iter()
            .find(|source| source.kind() == kind)
    }

    /// The flag, the overlay table, every source's connections, and what
    /// the connector service lists among the apps they are to.
    async fn snapshot(
        &self,
        user: &MacroUserIdStr<'static>,
        outage: SourceOutage<'_>,
    ) -> Result<Snapshot<Runtime::Server>> {
        self.snapshot_of(user, None, outage).await
    }

    /// [`Self::snapshot`] of only the sources that can count for `sought`;
    /// every source for `None`.
    async fn snapshot_of(
        &self,
        user: &MacroUserIdStr<'static>,
        sought: Option<Sought<'_>>,
        outage: SourceOutage<'_>,
    ) -> Result<Snapshot<Runtime::Server>> {
        let (service_flag, overlays, connections) = futures::join!(
            self.inner.service_flag.read(user),
            self.inner.overlays.read(),
            self.held(user, sought, outage),
        );
        let service_flag = match (service_flag, outage) {
            (Err(error), SourceOutage::Candidate(_)) => return Err(error.into()),
            (read, _) => ConnectorServiceFlag::from_read(read),
        };
        let overlays = overlays?;
        let mut connections = connections?;
        let service = match self
            .service_support(service_flag, &overlays, &connections)
            .await
        {
            Ok(service) => service,
            Err(error) if outage == SourceOutage::Skip => {
                tracing::warn!(error = ?error, "could not read the connector service's catalog; answering as if its rollout were off");
                tracing::Span::current().record("service_catalog_down", true);
                connections.retain(|connection| connection.source != SourceKind::ConnectorService);
                ServiceSupport::default()
            }
            Err(error) => return Err(error),
        };

        Ok(Snapshot {
            service_flag,
            overlays,
            service,
            connections,
        })
    }

    /// Every connection the user holds in the sources that can count for
    /// `sought`; in every source for `None`.
    async fn held(
        &self,
        user: &MacroUserIdStr<'static>,
        sought: Option<Sought<'_>>,
        outage: SourceOutage<'_>,
    ) -> Result<Vec<SourceConnection<Runtime::Server>>> {
        let listings = futures::future::join_all(
            self.inner
                .sources
                .iter()
                .filter(|source| {
                    sought.is_none_or(|sought| resolve::can_count(source.kind(), sought))
                })
                .map(|source| async move { (source.kind(), source.connections(user).await) }),
        )
        .await;

        let mut connections = Vec::new();
        for (kind, listing) in listings {
            match listing {
                Ok(held) => connections.extend(held),
                Err(error) if outage.skips(kind) => {
                    tracing::warn!(source = ?kind, error = ?error, "could not list a source's connections; answering without it");
                }
                Err(error) => return Err(error.into()),
            }
        }

        Ok(connections)
    }

    /// What the connector service lists among the apps `connections` are
    /// to. Only asked with the flag on: off, none of its connections counts.
    async fn service_support(
        &self,
        service_flag: ConnectorServiceFlag,
        overlays: &Overlays,
        connections: &[SourceConnection<Runtime::Server>],
    ) -> Result<ServiceSupport> {
        let (ConnectorServiceFlag::On, Some(service)) =
            (service_flag, self.source(SourceKind::ConnectorService))
        else {
            return Ok(ServiceSupport::default());
        };

        let apps: HashSet<ConnectorId> = connections
            .iter()
            .flat_map(|connection| resolve::identify(connection, overlays))
            .filter_map(|key| match key {
                ConnectorKey::App(app) => Some(app),
                ConnectorKey::Server(_) => None,
            })
            .collect();
        let answers = futures::future::join_all(apps.into_iter().map(|app| async move {
            let surfaces = service.supports(&app).await?;
            Ok::<_, rootcause::Report>(surfaces.map(|surfaces| (app, surfaces)))
        }))
        .await;

        let mut supported = Vec::new();
        for answer in answers {
            supported.extend(answer?);
        }

        Ok(ServiceSupport::new(supported))
    }

    /// The source whose connection counts for `app` for this user, and the
    /// key that source knows it by: an overlaid app's server for the native
    /// source, the app for every other.
    async fn designated(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<(&Arc<dyn Source<Runtime::Server>>, ConnectorKey)> {
        let (service_flag, overlays) = futures::join!(
            self.inner.service_flag.read(user),
            self.inner.overlays.read()
        );
        let service_flag = ConnectorServiceFlag::from_read(service_flag);
        let overlays = overlays?;

        let mut service = ServiceSupport::default();
        if let (ConnectorServiceFlag::On, Some(source)) =
            (service_flag, self.source(SourceKind::ConnectorService))
            && let Some(surfaces) = source.supports(app).await?
        {
            service = ServiceSupport::new([(app.clone(), surfaces)]);
        }

        // No source counts for the app, or the one that does is not
        // configured in this process: the app is not available.
        let (kind, source) = resolve::counted_source(app, service_flag, &overlays, &service)
            .and_then(|kind| Some((kind, self.source(kind)?)))
            .ok_or_else(|| ConnectorsError::UnknownApp(app.clone()))?;
        let key = match (kind, overlays.server_of(app)) {
            (SourceKind::Native, Some(server)) => ConnectorKey::Server(server.clone()),
            _ => ConnectorKey::App(app.clone()),
        };

        Ok((source, key))
    }

    /// Every connection the user holds that is to `key`, each with the
    /// source holding it. A native row at an overlay server is to every app
    /// overlaid there.
    async fn holding(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Vec<HeldConnection<'_, Runtime>>> {
        let (overlays, connections) = futures::join!(
            self.inner.overlays.read(),
            self.held(user, None, SourceOutage::Fail)
        );
        let overlays = overlays?;

        let mut holding: Vec<HeldConnection<'_, Runtime>> = Vec::new();
        for connection in connections? {
            if !resolve::identify(&connection, &overlays).contains(key) {
                continue;
            }
            let Some(source) = self.source(connection.source) else {
                continue;
            };
            let already = holding.iter().any(|(held_by, held)| {
                held_by.kind() == connection.source && *held == connection.key
            });
            if !already {
                holding.push((source, connection.key));
            }
        }

        if holding.is_empty() {
            return Err(ConnectorsError::NotFound(key.clone()));
        }

        Ok(holding)
    }

    /// The user's API access to `app`, as far as `outage` lets the answer
    /// go without a source.
    async fn api_handle(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        outage: SourceOutage<'_>,
    ) -> Result<Option<ApiHandle>> {
        // Only the sources that can count for `app`: a background sync asks
        // this for every holder of its app, and the GitHub link (one call to
        // the authentication service per user) never counts for another app.
        let snapshot = self
            .snapshot_of(user, Some(Sought::App(app)), outage)
            .await?;

        Ok(snapshot
            .resolve(user)
            .api
            .into_iter()
            .find(|handle| handle.app() == app))
    }

    /// The user's listing, as [`ConnectionManagementService::list`] answers.
    fn listing(
        user: &MacroUserIdStr<'static>,
        snapshot: &Snapshot<Runtime::Server>,
    ) -> Vec<Connector> {
        let resolution = snapshot.resolve(user);
        let mut listed: BTreeMap<ConnectorKey, Connector> = BTreeMap::new();
        for resolved in resolution.mcp.resolved() {
            let api_by_connecting = match &resolved.key {
                ConnectorKey::App(app) => resolve::provides_api(
                    app,
                    snapshot.service_flag,
                    &snapshot.overlays,
                    &snapshot.service,
                ),
                ConnectorKey::Server(_) => false,
            };
            listed.insert(
                resolved.key.clone(),
                Connector::new(
                    resolved.key.clone(),
                    resolved.name.clone(),
                    resolved.status,
                    true,
                    resolved.surfaces,
                )
                .with_account_label(resolved.account_label.clone())
                .with_api_by_connecting(api_by_connecting),
            );
        }

        // A connection the rules ignore still shows, as not connected, so the
        // user sees why and can connect the app the way that counts. It
        // reports what the counted source would provide.
        for connection in &snapshot.connections {
            for key in resolve::identify(connection, &snapshot.overlays) {
                let ConnectorKey::App(app) = &key else {
                    continue;
                };
                if listed.contains_key(&key) {
                    continue;
                }

                let counted = resolve::counted_source(
                    app,
                    snapshot.service_flag,
                    &snapshot.overlays,
                    &snapshot.service,
                );
                let surfaces = match counted {
                    Some(SourceKind::ConnectorService) => {
                        snapshot.service.surfaces(app).unwrap_or_default()
                    }
                    Some(SourceKind::Native | SourceKind::GithubLink) => Surfaces::new(true, false),
                    // No source serves the app: nothing to connect it with.
                    None => Surfaces::default(),
                };
                listed.insert(
                    key.clone(),
                    Connector::new(
                        key,
                        connection.name.clone(),
                        Status::NotConnected,
                        true,
                        surfaces,
                    ),
                );
            }
        }

        listed.into_values().collect()
    }
}

/// A source's refusal as the service error it means; anything else is
/// internal.
fn refusal_error(report: rootcause::Report) -> ConnectorsError {
    let Some(refusal) = report.downcast_current_context::<SourceRefusal>() else {
        return ConnectorsError::Internal(report);
    };

    match refusal.clone() {
        SourceRefusal::NotFound(key)
        | SourceRefusal::Unsupported(key @ ConnectorKey::Server(_)) => {
            ConnectorsError::NotFound(key)
        }
        SourceRefusal::NeedsReauth(key) => ConnectorsError::NeedsReauth(key),
        SourceRefusal::MissingScope { key, needed } => {
            ConnectorsError::MissingScope { key, needed }
        }
        SourceRefusal::Unavailable(key) => ConnectorsError::Unavailable(key),
        SourceRefusal::Unsupported(ConnectorKey::App(app)) => ConnectorsError::UnknownApp(app),
        SourceRefusal::NonPublic(url) => ConnectorsError::NonPublicServer(url),
        SourceRefusal::EmptyName => ConnectorsError::EmptyName,
    }
}

impl<Runtime: McpRuntime> McpConnectionsService for Connectors<Runtime> {
    type Server = Runtime::Server;
    type Tools = Runtime::Tools;

    #[tracing::instrument(name = "connectors.mcp_connections", skip_all, err, fields(connections = tracing::field::Empty, service_catalog_down = tracing::field::Empty))]
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<McpConnections<Runtime::Server>> {
        let snapshot = self.snapshot(user, SourceOutage::Skip).await?;
        let connections = snapshot.resolve(user).mcp;
        tracing::Span::current().record("connections", connections.handles().count());

        Ok(connections)
    }

    #[tracing::instrument(name = "connectors.mcp_connections_to", skip_all, err, fields(?sought, connections = tracing::field::Empty, service_catalog_down = tracing::field::Empty))]
    async fn connections_to(
        &self,
        user: &MacroUserIdStr<'static>,
        sought: Sought<'_>,
    ) -> Result<McpConnections<Runtime::Server>> {
        let snapshot = self
            .snapshot_of(user, Some(sought), SourceOutage::Skip)
            .await?;
        let connections = snapshot.resolve(user).mcp;
        tracing::Span::current().record("connections", connections.handles().count());

        Ok(connections)
    }

    #[tracing::instrument(name = "connectors.toolset", skip_all, fields(servers = connections.len(), dialed = tracing::field::Empty))]
    async fn toolset(&self, connections: &[McpHandle<Runtime::Server>]) -> Runtime::Tools {
        let dials = connections.iter().map(|handle| async move {
            handle
                .connection()
                .dial()
                .await
                .inspect_err(|error| {
                    tracing::warn!(connector = %handle.key(), error = ?error, "could not dial a connection; leaving its tools out");
                })
                .ok()
                .map(|client| DialedServer {
                    name: handle.name().to_owned(),
                    client,
                })
        });
        let servers: Vec<DialedServer<Runtime::Server>> = futures::future::join_all(dials)
            .await
            .into_iter()
            .flatten()
            .collect();
        tracing::Span::current().record("dialed", servers.len());

        Runtime::assemble(servers).await
    }

    #[tracing::instrument(name = "connectors.upstream", skip_all, err, fields(connector = %permitted.key()))]
    async fn upstream(
        &self,
        permitted: Permitted<'_, Runtime::Server>,
        context: &CallContext,
    ) -> Result<Upstream> {
        permitted
            .handle()
            .connection()
            .upstream(context)
            .await
            .map_err(refusal_error)
    }
}

impl<Runtime: McpRuntime> ApiConnectionsService for Connectors<Runtime> {
    #[tracing::instrument(name = "connectors.api_connection", skip(self, user), err)]
    async fn connection(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<ApiHandle>> {
        self.api_handle(user, app, SourceOutage::Fail).await
    }

    #[tracing::instrument(name = "connectors.provides_api", skip(self, user), err)]
    async fn provides_api(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<bool> {
        let (service_flag, overlays) = futures::join!(
            self.inner.service_flag.read(user),
            self.inner.overlays.read()
        );
        let service_flag = ConnectorServiceFlag::from_read(service_flag);
        let overlays = overlays?;
        let service = match (service_flag, self.source(SourceKind::ConnectorService)) {
            (ConnectorServiceFlag::On, Some(service)) => ServiceSupport::new(
                service
                    .supports(app)
                    .await?
                    .map(|surfaces| (app.clone(), surfaces)),
            ),
            _ => ServiceSupport::default(),
        };
        Ok(resolve::provides_api(
            app,
            service_flag,
            &overlays,
            &service,
        ))
    }

    #[tracing::instrument(name = "connectors.api_holders", skip(self), err, fields(candidates = tracing::field::Empty, holders = tracing::field::Empty))]
    async fn holders(&self, app: &ConnectorId) -> Result<Vec<ApiHandle>> {
        // Every source's holders are only candidates: each user's own
        // resolution decides whether their counted connection gives API.
        let listings = futures::future::join_all(
            self.inner
                .sources
                .iter()
                .map(|source| async move { (source.kind(), source.holders(app).await) }),
        )
        .await;
        // Each candidate once, with every source that listed them.
        let mut candidates: Vec<(MacroUserIdStr<'static>, Vec<SourceKind>)> = Vec::new();
        let mut index: HashMap<MacroUserIdStr<'static>, usize> = HashMap::new();
        for (kind, listing) in listings {
            for user in listing? {
                if let Some((_, sources)) = index.get(&user).and_then(|&at| candidates.get_mut(at))
                {
                    sources.push(kind);
                } else {
                    index.insert(user.clone(), candidates.len());
                    candidates.push((user, vec![kind]));
                }
            }
        }

        // A few users at a time. One user's failure fails the call: leaving
        // them out would read as their connection being gone.
        let mut holders = Vec::new();
        for batch in candidates.chunks(HOLDER_RESOLUTIONS_IN_FLIGHT) {
            let answers = futures::future::join_all(batch.iter().map(|(user, sources)| {
                self.api_handle(user, app, SourceOutage::Candidate(sources))
            }))
            .await;
            for answer in answers {
                holders.extend(answer?);
            }
        }
        let span = tracing::Span::current();
        span.record("candidates", candidates.len());
        span.record("holders", holders.len());

        Ok(holders)
    }

    #[tracing::instrument(name = "connectors.api_call", skip_all, err, fields(app = %connection.app()))]
    async fn call(&self, connection: &ApiHandle, request: ApiRequest) -> Result<ApiResponse> {
        connection
            .connection()
            .call(request)
            .await
            .map_err(refusal_error)
    }

    #[tracing::instrument(name = "connectors.api_call_bytes", skip_all, err, fields(app = %connection.app(), bytes = tracing::field::Empty))]
    async fn call_bytes(
        &self,
        connection: &ApiHandle,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse> {
        let response = connection
            .connection()
            .call_bytes(request, limit)
            .await
            .map_err(refusal_error)?;
        tracing::Span::current().record("bytes", response.body.len());
        Ok(response)
    }
}

impl<Runtime: McpRuntime> ConnectionManagementService for Connectors<Runtime> {
    #[tracing::instrument(name = "connectors.list", skip_all, err, fields(connectors = tracing::field::Empty))]
    async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<Connector>> {
        let snapshot = self.snapshot(user, SourceOutage::Fail).await?;
        let listing = Self::listing(user, &snapshot);
        tracing::Span::current().record("connectors", listing.len());

        Ok(listing)
    }

    #[tracing::instrument(name = "connectors.connectable", skip(self), err)]
    async fn connectable(&self, app: &ConnectorId) -> Result<bool> {
        // An overlaid app is Macro's own part of the catalog: it connects to
        // its vendor's server, whether or not a hosted source lists it.
        if self.inner.overlays.read().await?.is_overlaid(app) {
            return Ok(true);
        }
        let answers =
            futures::future::join_all(self.inner.sources.iter().map(|source| source.supports(app)))
                .await;

        // One source serving it is enough, even while another is down.
        let mut failure = None;
        for answer in answers {
            match answer {
                Ok(Some(_)) => return Ok(true),
                Ok(None) => {}
                Err(error) => failure = Some(error),
            }
        }

        match failure {
            Some(error) => Err(error.into()),
            None => Ok(false),
        }
    }

    #[tracing::instrument(name = "connectors.start_connect", skip(self, user), err)]
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        connecting: ConnectingFor,
        surface: Option<ConnectSurface>,
    ) -> Result<ConnectStep> {
        let (source, key) = match key {
            ConnectorKey::Server(_) => {
                let native = self
                    .source(SourceKind::Native)
                    .ok_or_else(|| ConnectorsError::NotFound(key.clone()))?;
                (native, key.clone())
            }
            ConnectorKey::App(app) => self.designated(user, app).await?,
        };
        if connecting == ConnectingFor::ManagedAccount && source.kind().signed_in_account_only() {
            return Err(ConnectorsError::SignedInAccountOnly(key));
        }

        source
            .start_connect(user, &key, connecting, surface)
            .await
            .map_err(refusal_error)
    }

    #[tracing::instrument(
        name = "connectors.complete_connect",
        skip(self, user, completion),
        err
    )]
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        completion: Option<ConnectCompletion>,
    ) -> Result<Completed<Connector>> {
        let (source, _) = self.designated(user, app).await?;
        // A native server finishes signing in on its OAuth callback, which
        // stores the grant itself and announces it; there is nothing left
        // to record here. A hosted flow answers the app it connected, which
        // is the one asked for unless the browser brought back another of
        // the user's flows.
        let (key, announce) = if source.kind() == SourceKind::Native {
            (ConnectorKey::App(app.clone()), false)
        } else {
            let completed = source
                .complete_connect(user, app, completion.as_ref())
                .await
                .map_err(refusal_error)?;
            (completed.connection.key, completed.announce)
        };

        // Another source being down cannot change whether this connection
        // counts, so the answer does not wait on it.
        let snapshot = self.snapshot(user, SourceOutage::Skip).await?;
        let connection = Self::listing(user, &snapshot)
            .into_iter()
            .find(|connector| *connector.key() == key)
            .ok_or(ConnectorsError::NotFound(key))?;
        Ok(Completed {
            connection,
            announce,
        })
    }

    #[tracing::instrument(name = "connectors.add_server", skip(self, user, name), err)]
    async fn add_server(
        &self,
        user: &MacroUserIdStr<'static>,
        url: ServerUrl,
        name: &str,
        added_by: AddedBy,
    ) -> Result<Connector> {
        if name.trim().is_empty() {
            return Err(ConnectorsError::EmptyName);
        }
        let servers = self
            .inner
            .servers
            .as_ref()
            .ok_or_else(|| ConnectorsError::NotFound(ConnectorKey::Server(url.clone())))?;
        let added = servers
            .add_server(user, &url, name, added_by)
            .await
            .map_err(refusal_error)?;

        // A server at an overlay's address is that app, not a server added
        // by URL (rule 5). Another source being down cannot change how the
        // new row counts, so the answer does not wait on it.
        let snapshot = self.snapshot(user, SourceOutage::Skip).await?;
        let keys = resolve::identify(&added, &snapshot.overlays);
        Self::listing(user, &snapshot)
            .into_iter()
            .find(|connector| keys.contains(connector.key()))
            .ok_or(ConnectorsError::NotFound(ConnectorKey::Server(url)))
    }

    #[tracing::instrument(name = "connectors.set_enabled", skip(self, user), err)]
    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> Result<()> {
        for (source, source_key) in self.holding(user, key).await? {
            source
                .set_enabled(user, &source_key, enabled)
                .await
                .map_err(refusal_error)?;
        }

        Ok(())
    }

    #[tracing::instrument(name = "connectors.rename", skip(self, user, name), err)]
    async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        name: &str,
    ) -> Result<()> {
        if name.trim().is_empty() {
            return Err(ConnectorsError::EmptyName);
        }
        for (source, source_key) in self.holding(user, key).await? {
            source
                .rename(user, &source_key, name)
                .await
                .map_err(refusal_error)?;
        }

        Ok(())
    }

    #[tracing::instrument(name = "connectors.remove", skip(self, user), err, fields(revocation = tracing::field::Empty))]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Revocation> {
        let mut revocation = Revocation::Revoked;
        for (source, source_key) in self.holding(user, key).await? {
            let removed = source
                .remove(user, &source_key)
                .await
                .map_err(refusal_error)?;
            revocation = revocation.and(removed);
        }
        tracing::Span::current().record("revocation", tracing::field::debug(revocation));

        Ok(revocation)
    }

    #[tracing::instrument(
        name = "connectors.remove_all",
        skip_all,
        fields(removed = tracing::field::Empty, failed = tracing::field::Empty)
    )]
    async fn remove_all(&self, account: &ClosingAccount) -> ClosedConnections {
        let user = account.user();
        // Each source on its own: one that can't list or revoke leaves the
        // rest to be removed, and fails the call at the end.
        let mut removed = Vec::new();
        let mut failure = None;
        let mut failed = 0;
        for source in &self.inner.sources {
            let held = match source.connections(user).await {
                Ok(held) => held,
                Err(error) => {
                    tracing::warn!(source = ?source.kind(), error = ?error, "could not list a source's connections to remove them");
                    failed += 1;
                    failure.get_or_insert(refusal_error(error));
                    continue;
                }
            };
            for connection in held {
                match source
                    .close(user, &connection.key)
                    .await
                    .map_err(refusal_error)
                {
                    Ok(()) => removed.push(connection.key),
                    // Gone between listing and removing it: what was wanted.
                    Err(ConnectorsError::NotFound(_)) => {}
                    Err(error) => {
                        tracing::warn!(source = ?source.kind(), key = %connection.key, error = ?error, "could not remove a connection");
                        failed += 1;
                        failure.get_or_insert(error);
                    }
                }
            }
        }
        tracing::Span::current().record("removed", removed.len());
        tracing::Span::current().record("failed", failed);

        ClosedConnections { removed, failure }
    }
}
