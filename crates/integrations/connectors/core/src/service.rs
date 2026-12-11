//! The three services other crates use, and [`Connectors`], the one
//! implementation of all three. They are the only way in: no other crate can
//! read a source's store or the overlay table, or build a handle by hand.

use crate::catalog::{ComposioApps, ConnectorSupport, HostedApps, NangoApps, Overlays};
use crate::models::{
    AddedBy, AgentAccount, ApiBytesResponse, ApiHandle, ApiRequest, ApiResponse, ClosedConnections,
    ConnectRedirect, ConnectStep, ConnectingFor, Connector, ConnectorId, ConnectorKey,
    ConnectorsError, McpConnections, McpHandle, Permitted, Provider, ReplacedConnection, Result,
    ServerUrl, Sought, Status, Surfaces, Upstream, VendorRevocation,
};
use crate::ports::{
    DialedServer, HostedAppsReader, McpRuntime, OverlayCatalog, RolloutFlagReader, RolloutFlags,
    ServerDirectory, Source, SourceConnection, SourceKind, SourceRefusal,
};
use crate::resolve::{self, ComposioFlag, ConnectV2Flag, NangoFlag, Resolution, Rollout};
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
    /// reach it. For an app the user cannot use yet
    /// ([`McpConnections::permit_unconnected`]), the upstream its counted
    /// source addresses them at without a connection, which lists tools but
    /// must not be sent a call; [`ConnectorsError::NotFound`] when that
    /// source cannot address them.
    fn upstream(
        &self,
        permitted: Permitted<'_, Self::Server>,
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

    /// Every user with API access to an app. Granola's background sync uses
    /// this, and stops the sync of anyone left out, so the answer never
    /// leaves out a user it could not resolve: the call fails instead, and
    /// the caller retries. Only a source that lists the user as holding the
    /// app can fail it; any other source being down does not.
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
    /// What the web shows: each app or URL server with its status. While
    /// the connector's catalog can't be read, its connections are left out
    /// and everything else still lists; a source's store being down fails.
    fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<Connector>>> + Send;

    /// The apps the user held through Pipedream that the `connect-v2` flag
    /// stopped reading and that they have not connected again, by name:
    /// what the web asks them to reconnect. Empty with the flag off (or
    /// unreadable), where those connections still count.
    fn replaced(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<ReplacedConnection>>> + Send;

    /// Who would serve each of `apps` for the user, as the rules decide
    /// which source counts for it. An app nothing serves for this user is
    /// left out.
    fn providers(
        &self,
        user: &MacroUserIdStr<'static>,
        apps: &[ConnectorId],
    ) -> impl Future<Output = Result<BTreeMap<ConnectorId, Provider>>> + Send;

    /// Whether an app exists in the catalog at all. Agent app pins use this.
    fn connectable(&self, app: &ConnectorId) -> impl Future<Output = Result<bool>> + Send;

    /// Begin connecting an app, or signing in to a server added by URL.
    fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        connecting: ConnectingFor,
    ) -> impl Future<Output = Result<ConnectStep>> + Send;

    /// Record the connection the user just finished making to an app.
    fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> impl Future<Output = Result<Connector>> + Send;

    /// The account the connect flow a redirect's `state` names is for, so
    /// the caller can be checked against it before anything is redeemed.
    /// [`ConnectorsError::UnknownConnect`] when no source started it.
    fn redirect_account(
        &self,
        state: &str,
    ) -> impl Future<Output = Result<MacroUserIdStr<'static>>> + Send;

    /// Finish the connect flow `redirect` ends, for `user` (the account
    /// [`redirect_account`](Self::redirect_account) named), and answer the
    /// connection it made.
    fn finish_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        redirect: &ConnectRedirect,
    ) -> impl Future<Output = Result<Connector>> + Send;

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

    /// Remove a connection, and answer what happened at the vendor where its
    /// source can tell (the worst outcome when several sources held it).
    /// Removing GitHub unlinks the account.
    fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> impl Future<Output = Result<Option<VendorRevocation>>> + Send;

    /// Remove every connection an agent account holds in every source,
    /// revoking each where its source can, and answer what was removed.
    /// Holding none is not a failure. One that fails to go does not stop the
    /// rest: the answer carries both what went and the failure, and calling
    /// again finishes the job.
    fn remove_all(&self, account: &AgentAccount) -> impl Future<Output = ClosedConnections> + Send;
}

/// The connector service's pushed grant events (RFC 8417 Security Event
/// Tokens, delivered per RFC 8935).
pub trait ConnectorEventsService: Send + Sync + 'static {
    /// Verify one pushed event and apply it. Applying is idempotent: the
    /// connector redelivers until it is accepted.
    fn receive(
        &self,
        token: &[u8],
    ) -> impl Future<Output = std::result::Result<(), EventRefusal>> + Send;
}

/// Why a pushed event was not accepted.
#[derive(Debug, thiserror::Error)]
pub enum EventRefusal {
    /// The event does not verify; `code` is RFC 8935's `err`.
    #[error("refused event: {code}")]
    Invalid {
        /// `invalid_request`, `invalid_key`, `invalid_issuer` or
        /// `invalid_audience`.
        code: &'static str,
    },
    /// Applying it failed; the connector delivers it again.
    #[error("could not apply the event: {0:?}")]
    Failed(rootcause::Report),
}

/// How many users [`ApiConnectionsService::holders`] resolves at once.
const HOLDER_RESOLUTIONS_IN_FLIGHT: usize = 8;

/// The connection services over every source and the overlay table. Cheap to clone; built once per process by `composition`.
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
    rollout: Box<dyn ReadRolloutFlags>,
    overlays: Box<dyn ReadOverlays>,
    /// The apps Nango serves to a user on `connect-v2` and `nango`, read
    /// only for such a user; empty without Nango.
    nango: Box<dyn ReadHostedApps>,
    /// The apps Composio serves to a user on `connect-v2` and `composio`,
    /// read only for such a user; empty without Composio.
    composio: Box<dyn ReadHostedApps>,
}

/// [`HostedAppsReader`], object-safe (`#[async_trait]`) so [`Connectors`]
/// names no adapter type.
#[async_trait::async_trait]
trait ReadHostedApps: Send + Sync {
    async fn read(&self) -> HostedApps;
}

#[async_trait::async_trait]
impl<C: HostedAppsReader> ReadHostedApps for C {
    async fn read(&self) -> HostedApps {
        HostedAppsReader::read(self).await
    }
}

/// [`RolloutFlagReader`], object-safe (`#[async_trait]`) so [`Connectors`]
/// names no adapter type.
#[async_trait::async_trait]
trait ReadRolloutFlags: Send + Sync {
    async fn read(&self, user: &MacroUserIdStr<'static>)
    -> Result<RolloutFlags, rootcause::Report>;
}

#[async_trait::async_trait]
impl<F: RolloutFlagReader> ReadRolloutFlags for F {
    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<RolloutFlags, rootcause::Report> {
        RolloutFlagReader::read(self, user).await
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
/// listing, or the connector's catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceOutage<'a> {
    /// Answer without what is down. Safe for tool loading: leaving a source
    /// out only removes connections, and the rules never count a connection
    /// from a source other than the one they name. The connector's catalog
    /// being unreachable leaves the connector's connections out.
    Skip,
    /// Fail the call: a listing or API lookup must not report "not
    /// connected" because a store was down.
    Fail,
    /// The user's listing: fail when a source's store is down, as
    /// [`Self::Fail`], but answer without the connector's connections when
    /// only its catalog can't be read, so Macro's own apps and servers added
    /// by URL still list while the connector is unreachable.
    Listing,
    /// Resolving a candidate from [`ApiConnectionsService::holders`], which
    /// the named sources listed as holding the app: fail when one of them
    /// cannot list, or when the flag or the connector's catalog cannot be
    /// read, since any of those can change which connection counts. Answer
    /// without any other source: by its own holder listing it holds no
    /// enabled connection to the app, so leaving it out changes nothing.
    Candidate(&'a [SourceKind]),
}

impl SourceOutage<'_> {
    /// Whether the answer may go on without `kind`'s listing.
    fn skips(self, kind: SourceKind) -> bool {
        match self {
            Self::Skip => true,
            Self::Fail | Self::Listing => false,
            Self::Candidate(needed) => !needed.contains(&kind),
        }
    }

    /// Whether the answer may go on without the connector's catalog, and so
    /// without the connector's connections.
    fn skips_connector_catalog(self) -> bool {
        matches!(self, Self::Skip | Self::Listing)
    }
}

/// Everything the rules need for one user.
struct Snapshot<Server> {
    flag: ConnectV2Flag,
    overlays: Overlays,
    connector: ConnectorSupport,
    nango: Arc<NangoApps>,
    composio: Arc<ComposioApps>,
    connections: Vec<SourceConnection<Server>>,
}

impl<Server> Snapshot<Server> {
    fn resolve(&self, user: &MacroUserIdStr<'static>) -> Resolution<Server> {
        resolve::resolve(
            user,
            self.flag,
            &self.overlays,
            &self.connector,
            &self.nango,
            &self.composio,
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
    /// The services over `sources` (at most one of each kind), with `nango`
    /// the apps the Nango source serves to a user on `connect-v2` and
    /// `nango` (empty without it), and `composio` the same for Composio and
    /// the `composio` flag.
    pub fn new(
        sources: Vec<Arc<dyn Source<Runtime::Server>>>,
        servers: Option<Arc<dyn ServerDirectory<Runtime::Server>>>,
        rollout: impl RolloutFlagReader,
        overlays: impl OverlayCatalog,
        nango: impl HostedAppsReader,
        composio: impl HostedAppsReader,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                sources,
                servers,
                rollout: Box::new(rollout),
                overlays: Box::new(overlays),
                nango: Box::new(nango),
                composio: Box::new(composio),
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

    /// The apps Nango serves to a user under `rollout`: read from Nango
    /// only for a user on `nango`.
    async fn nango_apps(&self, rollout: Rollout) -> Arc<NangoApps> {
        let read = match rollout.nango {
            NangoFlag::On => self.inner.nango.read().await,
            NangoFlag::Off => NangoApps::default(),
        };
        rollout.nango_apps(&Arc::new(read))
    }

    /// The apps Composio serves to a user under `rollout`: read from
    /// Composio only for a user on `composio`.
    async fn composio_apps(&self, rollout: Rollout) -> Arc<ComposioApps> {
        let read = match rollout.composio {
            ComposioFlag::On => self.inner.composio.read().await,
            ComposioFlag::Off => ComposioApps::default(),
        };
        rollout.composio_apps(&Arc::new(read))
    }

    /// The user's flags, read as the rules read them (a failed read is
    /// off).
    async fn rollout(&self, user: &MacroUserIdStr<'static>) -> Rollout {
        Rollout::from_read(self.inner.rollout.read(user).await)
    }

    /// The flag, the overlay table, the connections of every source the flag
    /// reads, and what the connector serves among the apps they are to.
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
        let (rollout, overlays) =
            futures::join!(self.inner.rollout.read(user), self.inner.overlays.read());
        let rollout = match (rollout, outage) {
            (Err(error), SourceOutage::Candidate(_)) => return Err(error.into()),
            (read, _) => Rollout::from_read(read),
        };
        let flag = rollout.flag;
        let overlays = overlays?;
        let mut connections = self.held(user, rollout, sought, outage).await?;
        let connector = match self.connector_support(flag, &overlays, &connections).await {
            Ok(connector) => connector,
            Err(error) if outage.skips_connector_catalog() => {
                tracing::warn!(error = ?error, "could not read the connector's catalog; answering without its connections");
                tracing::Span::current().record("connector_catalog_down", true);
                connections.retain(|connection| connection.source != SourceKind::ConnectV2);
                ConnectorSupport::default()
            }
            Err(error) => return Err(error),
        };

        let (nango, composio) =
            futures::join!(self.nango_apps(rollout), self.composio_apps(rollout));

        Ok(Snapshot {
            flag,
            overlays,
            connector,
            nango,
            composio,
            connections,
        })
    }

    /// What the connector serves among the apps `connections` are to. Only
    /// asked with the flag on: off, no connector connection is read.
    async fn connector_support(
        &self,
        flag: ConnectV2Flag,
        overlays: &Overlays,
        connections: &[SourceConnection<Runtime::Server>],
    ) -> Result<ConnectorSupport> {
        let apps: HashSet<ConnectorId> = connections
            .iter()
            .flat_map(|connection| resolve::identify_under(flag, connection, overlays))
            .filter_map(|key| match key {
                ConnectorKey::App(app) => Some(app),
                ConnectorKey::Server(_) => None,
            })
            .collect();
        self.connector_support_of(flag, apps).await
    }

    /// What the connector serves among `apps`. Only asked with the flag on.
    async fn connector_support_of(
        &self,
        flag: ConnectV2Flag,
        apps: HashSet<ConnectorId>,
    ) -> Result<ConnectorSupport> {
        let (ConnectV2Flag::On, Some(connector)) = (flag, self.source(SourceKind::ConnectV2))
        else {
            return Ok(ConnectorSupport::default());
        };

        let answers = futures::future::join_all(apps.into_iter().map(|app| async move {
            let surfaces = connector.supports(&app).await?;
            Ok::<_, rootcause::Report>(surfaces.map(|surfaces| (app, surfaces)))
        }))
        .await;

        let mut supported = Vec::new();
        for answer in answers {
            supported.extend(answer?);
        }

        Ok(ConnectorSupport::new(supported))
    }

    /// Every connection the user holds in the sources `rollout` reads that
    /// can count for `sought`; in every such source for `None`.
    async fn held(
        &self,
        user: &MacroUserIdStr<'static>,
        rollout: Rollout,
        sought: Option<Sought<'_>>,
        outage: SourceOutage<'_>,
    ) -> Result<Vec<SourceConnection<Runtime::Server>>> {
        let listings = futures::future::join_all(
            self.inner
                .sources
                .iter()
                .filter(|source| resolve::reads(source.kind(), rollout))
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

    /// The source whose connection counts for `app` for this user, and the
    /// key that source knows it by: an overlaid app's server for the native
    /// source, the app for every other.
    async fn designated(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<(&Arc<dyn Source<Runtime::Server>>, ConnectorKey)> {
        let (rollout, overlays) = futures::join!(self.rollout(user), self.inner.overlays.read());
        let flag = rollout.flag;
        let overlays = overlays?;

        let nango = &self.nango_apps(rollout).await;
        let composio = &self.composio_apps(rollout).await;
        let mut connector = ConnectorSupport::default();
        if let (ConnectV2Flag::On, Some(source)) = (flag, self.source(SourceKind::ConnectV2))
            && let Some(surfaces) = source.supports(app).await?
        {
            connector = ConnectorSupport::new([(app.clone(), surfaces)]);
        }

        let kind = resolve::counted_source(app, flag, &overlays, &connector, nango, composio)
            .ok_or_else(|| ConnectorsError::UnknownApp(app.clone()))?;
        let source = self
            .source(kind)
            .ok_or_else(|| ConnectorsError::UnknownApp(app.clone()))?;
        let key = match (kind, overlays.server_of(app)) {
            (SourceKind::Native, Some(server)) => ConnectorKey::Server(server.clone()),
            _ => ConnectorKey::App(app.clone()),
        };

        Ok((source, key))
    }

    /// The app a connect to `app` goes through for `user` (rule 10): a
    /// product of a connector provider is connected as that provider with
    /// the flag on.
    async fn connect_app(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<ConnectorId> {
        let flag = self.rollout(user).await.flag;
        let (ConnectV2Flag::On, Some(connector)) = (flag, self.source(SourceKind::ConnectV2))
        else {
            return Ok(app.clone());
        };
        let served = connector.supports(app).await?.is_some();
        let provider = match served {
            true => None,
            false => connector.provider_of(app).await?,
        };
        Ok(resolve::connect_app(app, flag, served, provider.as_ref()))
    }

    /// The upstream an app's counted source addresses a user at who holds
    /// no usable connection to it, or [`ConnectorsError::NotFound`] when that
    /// source cannot.
    async fn address_unconnected(
        &self,
        permitted: &Permitted<'_, Runtime::Server>,
    ) -> Result<Upstream> {
        let key = permitted.key();
        let ConnectorKey::App(app) = key else {
            return Err(ConnectorsError::NotFound(key.clone()));
        };
        let user = permitted.user();
        let (source, _) = self.designated(user, app).await?;
        source
            .address_unconnected(user, app)
            .await
            .map_err(refusal_error)?
            .ok_or_else(|| ConnectorsError::NotFound(key.clone()))
    }

    /// Every connection the user holds that is to `key`, each with the
    /// source holding it, among the sources the user's flag reads: a change
    /// never reaches the connections the flag sets aside. A native row at an
    /// overlay server is to every app overlaid there.
    async fn holding(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Vec<HeldConnection<'_, Runtime>>> {
        let (rollout, overlays) = futures::join!(self.rollout(user), self.inner.overlays.read());
        let flag = rollout.flag;
        let overlays = overlays?;
        let connections = self.held(user, rollout, None, SourceOutage::Fail).await;

        let mut holding: Vec<HeldConnection<'_, Runtime>> = Vec::new();
        for connection in connections? {
            if !resolve::identify_under(flag, &connection, &overlays).contains(key) {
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
        let api = snapshot.resolve(user).api;

        // The connector's catalog is asked which provider `app` is a
        // product of only when the user has no access to `app` itself.
        let direct = api.iter().any(|handle| handle.app() == app);
        let provider = match (direct, snapshot.flag, self.source(SourceKind::ConnectV2)) {
            (false, ConnectV2Flag::On, Some(connector)) => connector.provider_of(app).await?,
            _ => None,
        };

        Ok(resolve::api_access(
            api,
            app,
            snapshot.flag,
            provider.as_ref(),
        ))
    }

    /// The user's listing, as [`ConnectionManagementService::list`] answers.
    fn listing(
        user: &MacroUserIdStr<'static>,
        snapshot: &Snapshot<Runtime::Server>,
    ) -> Vec<Connector> {
        let resolution = snapshot.resolve(user);
        let mut listed: BTreeMap<ConnectorKey, Connector> = BTreeMap::new();
        for resolved in resolution.mcp.resolved() {
            listed.insert(
                resolved.key.clone(),
                Connector::new(
                    resolved.key.clone(),
                    resolved.name.clone(),
                    resolved.status,
                    true,
                    resolved.surfaces,
                    resolved.provider,
                )
                .needing_more_access(resolved.needs_more_access),
            );
        }

        // A connection the rules ignore still shows, as not connected, so the
        // user sees why and can connect the app the way that counts. It
        // reports what the counted source would provide.
        for connection in &snapshot.connections {
            for key in resolve::identify_under(snapshot.flag, connection, &snapshot.overlays) {
                let ConnectorKey::App(app) = &key else {
                    continue;
                };
                if listed.contains_key(&key) {
                    continue;
                }

                // An app nothing serves for this user can't be connected,
                // so it isn't offered.
                let Some(counted) = resolve::counted_source(
                    app,
                    snapshot.flag,
                    &snapshot.overlays,
                    &snapshot.connector,
                    &snapshot.nango,
                    &snapshot.composio,
                ) else {
                    continue;
                };
                let surfaces = match counted {
                    SourceKind::ConnectV2 => snapshot.connector.surfaces(app).unwrap_or_default(),
                    SourceKind::Pipedream | SourceKind::Nango => Surfaces::new(true, true)
                        .naming_account(true)
                        .downloading(true),
                    SourceKind::Composio => Surfaces::new(true, true).naming_account(true),
                    SourceKind::Native | SourceKind::GithubLink => Surfaces::new(true, false),
                };
                listed.insert(
                    key.clone(),
                    Connector::new(
                        key,
                        connection.name.clone(),
                        Status::NotConnected,
                        true,
                        surfaces,
                        counted.app_provider(),
                    ),
                );
            }
        }

        listed.into_values().collect()
    }
}

/// A source's refusal as the service error it means; anything else is an
/// outage or internal, as [`ConnectorsError::from`] tells them apart.
fn refusal_error(report: rootcause::Report) -> ConnectorsError {
    let Some(refusal) = report.downcast_current_context::<SourceRefusal>() else {
        return ConnectorsError::from(report);
    };

    match refusal.clone() {
        SourceRefusal::NotFound(key)
        | SourceRefusal::Unsupported(key @ ConnectorKey::Server(_)) => {
            ConnectorsError::NotFound(key)
        }
        // Both are answered the same way: connect the app again.
        SourceRefusal::NeedsReauth(key) | SourceRefusal::NeedsScope(key) => {
            ConnectorsError::NeedsReauth(key)
        }
        SourceRefusal::Unsupported(ConnectorKey::App(app)) => ConnectorsError::UnknownApp(app),
        SourceRefusal::NonPublic(url) => ConnectorsError::NonPublicServer(url),
        SourceRefusal::EmptyName => ConnectorsError::EmptyName,
        SourceRefusal::UnknownConnect => ConnectorsError::UnknownConnect,
        SourceRefusal::RefusedConnect(reason) => ConnectorsError::RefusedConnect(reason),
        SourceRefusal::Misconfigured => ConnectorsError::ConnectMisconfigured(report),
    }
}

impl<Runtime: McpRuntime> McpConnectionsService for Connectors<Runtime> {
    type Server = Runtime::Server;
    type Tools = Runtime::Tools;

    #[tracing::instrument(name = "connectors.mcp_connections", skip_all, err, fields(connections = tracing::field::Empty, connector_catalog_down = tracing::field::Empty))]
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<McpConnections<Runtime::Server>> {
        let snapshot = self.snapshot(user, SourceOutage::Skip).await?;
        let connections = snapshot.resolve(user).mcp;
        tracing::Span::current().record("connections", connections.handles().count());

        Ok(connections)
    }

    #[tracing::instrument(name = "connectors.mcp_connections_to", skip_all, err, fields(?sought, connections = tracing::field::Empty, connector_catalog_down = tracing::field::Empty))]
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
                .dial_servers()
                .await
                .inspect_err(|error| {
                    tracing::warn!(connector = %handle.key(), error = ?error, "could not dial a connection; leaving its tools out");
                })
                .unwrap_or_default()
                .into_iter()
                .map(|(server, client)| DialedServer {
                    name: match server {
                        Some(server) => format!("{} {server}", handle.name()),
                        None => handle.name().to_owned(),
                    },
                    client,
                })
                .collect::<Vec<_>>()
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
    async fn upstream(&self, permitted: Permitted<'_, Runtime::Server>) -> Result<Upstream> {
        match permitted.handle() {
            Some(handle) => handle.connection().upstream().await.map_err(refusal_error),
            None => self.address_unconnected(&permitted).await,
        }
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
    #[tracing::instrument(name = "connectors.list", skip_all, err, fields(connectors = tracing::field::Empty, connector_catalog_down = tracing::field::Empty))]
    async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<Connector>> {
        let snapshot = self.snapshot(user, SourceOutage::Listing).await?;
        let listing = Self::listing(user, &snapshot);
        tracing::Span::current().record("connectors", listing.len());

        Ok(listing)
    }

    #[tracing::instrument(name = "connectors.replaced", skip_all, err, fields(replaced = tracing::field::Empty))]
    async fn replaced(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<ReplacedConnection>> {
        if self.rollout(user).await.flag == ConnectV2Flag::Off {
            return Ok(Vec::new());
        }
        let Some(pipedream) = self.source(SourceKind::Pipedream) else {
            return Ok(Vec::new());
        };

        // Pipedream's rows are Macro's own table: reading them calls no one.
        let (held, snapshot) = futures::join!(
            pipedream.connections(user),
            self.snapshot(user, SourceOutage::Skip)
        );
        let connected: HashSet<ConnectorKey> = Self::listing(user, &snapshot?)
            .into_iter()
            .filter(|connector| connector.status() == Status::Connected)
            .map(|connector| connector.key().clone())
            .collect();

        // One entry per app (`slack_v2` is `slack`), in name order.
        let mut replaced: BTreeMap<ConnectorId, ReplacedConnection> = BTreeMap::new();
        for connection in held? {
            let ConnectorKey::App(app) = &connection.key else {
                continue;
            };
            if !connection.enabled || connected.contains(&connection.key) {
                continue;
            }
            replaced
                .entry(app.clone())
                .or_insert_with(|| ReplacedConnection::new(app.clone(), connection.name));
        }
        let mut replaced: Vec<_> = replaced.into_values().collect();
        replaced.sort_by(|a, b| a.name().cmp(b.name()).then_with(|| a.app().cmp(b.app())));
        tracing::Span::current().record("replaced", replaced.len());

        Ok(replaced)
    }

    #[tracing::instrument(name = "connectors.provider", skip_all, err, fields(apps = apps.len()))]
    async fn providers(
        &self,
        user: &MacroUserIdStr<'static>,
        apps: &[ConnectorId],
    ) -> Result<BTreeMap<ConnectorId, Provider>> {
        let (rollout, overlays) = futures::join!(self.rollout(user), self.inner.overlays.read());
        let overlays = overlays?;
        let connector = self
            .connector_support_of(rollout.flag, apps.iter().cloned().collect())
            .await?;
        let nango = self.nango_apps(rollout).await;
        let composio = self.composio_apps(rollout).await;

        Ok(apps
            .iter()
            .filter_map(|app| {
                resolve::counted_source(app, rollout.flag, &overlays, &connector, &nango, &composio)
                    .map(|source| (app.clone(), source.app_provider()))
            })
            .collect())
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
    ) -> Result<ConnectStep> {
        let (source, key) = match key {
            ConnectorKey::Server(_) => {
                let native = self
                    .source(SourceKind::Native)
                    .ok_or_else(|| ConnectorsError::NotFound(key.clone()))?;
                (native, key.clone())
            }
            // A source refuses an app it cannot connect (Pipedream one its
            // directory does not list) as unsupported: an unknown app.
            ConnectorKey::App(app) => {
                let app = &self.connect_app(user, app).await?;
                self.designated(user, app).await?
            }
        };
        if connecting == ConnectingFor::ManagedAccount && source.kind().signed_in_account_only() {
            return Err(ConnectorsError::SignedInAccountOnly(key));
        }

        source
            .start_connect(user, &key)
            .await
            .map_err(refusal_error)
    }

    #[tracing::instrument(name = "connectors.complete_connect", skip(self, user), err)]
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Connector> {
        let app = &self.connect_app(user, app).await?;
        let (source, _) = self.designated(user, app).await?;
        // A native server finishes signing in on its OAuth callback, which
        // stores the grant itself; there is nothing left to record here.
        if source.kind() != SourceKind::Native {
            source
                .complete_connect(user, app)
                .await
                .map_err(refusal_error)?;
        }

        // Another source being down cannot change whether this connection
        // counts, so the answer does not wait on it.
        let key = ConnectorKey::App(app.clone());
        let snapshot = self.snapshot(user, SourceOutage::Skip).await?;
        Self::listing(user, &snapshot)
            .into_iter()
            .find(|connector| *connector.key() == key)
            .ok_or(ConnectorsError::NotFound(key))
    }

    #[tracing::instrument(name = "connectors.redirect_account", skip_all, err)]
    async fn redirect_account(&self, state: &str) -> Result<MacroUserIdStr<'static>> {
        for source in &self.inner.sources {
            if let Some(user) = source.redirect_account(state).await? {
                return Ok(user);
            }
        }
        Err(ConnectorsError::UnknownConnect)
    }

    #[tracing::instrument(name = "connectors.finish_connect", skip_all, fields(app = tracing::field::Empty), err)]
    async fn finish_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        redirect: &ConnectRedirect,
    ) -> Result<Connector> {
        let mut owner = None;
        for source in &self.inner.sources {
            if source.redirect_account(&redirect.state).await?.as_ref() == Some(user) {
                owner = Some(source);
                break;
            }
        }
        let source = owner.ok_or(ConnectorsError::UnknownConnect)?;
        let app = source
            .finish_redirect(user, redirect)
            .await
            .map_err(refusal_error)?;
        tracing::Span::current().record("app", app.as_str());

        let key = ConnectorKey::App(app);
        let snapshot = self.snapshot(user, SourceOutage::Skip).await?;
        Self::listing(user, &snapshot)
            .into_iter()
            .find(|connector| *connector.key() == key)
            .ok_or(ConnectorsError::NotFound(key))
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

        // With the flag off, a server at an overlay's address is that app,
        // not a server added by URL (rule 5). Another source being down cannot change how the
        // new row counts, so the answer does not wait on it.
        let snapshot = self.snapshot(user, SourceOutage::Skip).await?;
        let keys = resolve::identify_under(snapshot.flag, &added, &snapshot.overlays);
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

    #[tracing::instrument(name = "connectors.remove", skip(self, user), err)]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Option<VendorRevocation>> {
        let mut outcome = None;
        for (source, source_key) in self.holding(user, key).await? {
            let revocation = source
                .remove_reporting(user, &source_key)
                .await
                .map_err(refusal_error)?;
            outcome = outcome.max(revocation);
        }

        Ok(outcome)
    }

    #[tracing::instrument(
        name = "connectors.remove_all",
        skip_all,
        fields(removed = tracing::field::Empty, failed = tracing::field::Empty)
    )]
    async fn remove_all(&self, account: &AgentAccount) -> ClosedConnections {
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
