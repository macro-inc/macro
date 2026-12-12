//! The services other crates use, and [`Connectors`], the one
//! implementation of all of them. They are the only way in: no other crate
//! can read a source's store, or build a handle by hand.
//!
//! [`Connectors`] runs over a [`SourceSet`] and the catalog tables. It never
//! asks which source it holds: where a new connection goes is the
//! integration's serving row, what a connection counts as is its source's
//! row, what an app offers is its source's own catalog
//! ([`Source::apps`](crate::source::Source::apps)) and declared
//! [`SourceInfo`], and what only some sources can do is a capability they
//! registered.

use crate::discovery::{
    AppDetails, Availability, CatalogApp, CatalogPage, ConnectorCatalogService, DEFAULT_PAGE_SIZE,
    MAX_PAGE_SIZE, page,
};
use crate::models::{
    AddedBy, AgentAccount, ApiBytesResponse, ApiHandle, ApiRequest, ApiResponse, ClosedConnections,
    ConnectRedirect, ConnectStep, ConnectingFor, Connector, ConnectorId, ConnectorKey,
    ConnectorsError, FinishedConnect, InvalidServerAuth, McpConnections, McpHandle, Permitted,
    PreviousApp, Result, ServerUrl, Sought, StaticServerAuth, Status, Surfaces, Upstream,
    VendorRevocation,
};
use crate::ports::{CatalogStore, DialedServer, McpRuntime, SourceRefusal};
use crate::resolve::{self, Held, Resolution};
use crate::served::{
    Actor, AuditSink, CallScope, CallStatus, Endpoint, Served, ServedBy, api_path,
};
use crate::serving::{
    CatalogTable, IntegrationApp, IntegrationRow, Notice, Offer, SourceApp, SourceAppId,
};
use crate::source::{
    ConnectRequest, ConnectTarget, ConnectionChange, Finish, Provider, Registered, RemoveMode,
    SourceId, SourceInfo, SourceSet, UserId,
};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// MCP access to a user's connections.
pub trait McpConnectionsService: Send + Sync + 'static {
    /// The live session a dial opens (the MCP client's, outside the core).
    type Server: Send + Sync + 'static;
    /// The tools [`Self::toolset`] builds (outside the core).
    type Tools: Send;

    /// Everything this user has, already decided by the rules; every handle
    /// records its calls as made by `actor`.
    fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
        actor: Actor,
    ) -> impl Future<Output = Result<McpConnections<Self::Server>>> + Send;

    /// [`Self::connections`] for a caller that wants one app or server and
    /// asks on every request: reads only the sources whose connections can
    /// count for `sought` (those with a row of the app; the server
    /// directory for servers). The answer holds everything `sought` names,
    /// and may leave out anything else.
    fn connections_to(
        &self,
        user: &MacroUserIdStr<'static>,
        sought: Sought<'_>,
        actor: Actor,
    ) -> impl Future<Output = Result<McpConnections<Self::Server>>> + Send;

    /// Tools for in-process agents. A connection that fails to dial is left
    /// out, not an error.
    fn toolset(
        &self,
        connections: &[McpHandle<Self::Server>],
    ) -> impl Future<Output = Self::Tools> + Send;

    /// The upstream call for the sandbox proxy. Takes proof the session may
    /// reach it. For an app the user cannot use yet
    /// ([`McpConnections::permit_unconnected`]), the upstream its serving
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
    /// This user's API access to one app, if their connection provides it,
    /// its calls recorded as made by `actor`.
    fn connection(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        actor: Actor,
    ) -> impl Future<Output = Result<Option<ApiHandle>>> + Send;

    /// Every user with API access to an app, each handle's calls recorded
    /// as made by `actor`. A background sync uses this, and stops the sync
    /// of anyone left out, so the answer never leaves out a user it could
    /// not resolve: the call fails instead, and the caller retries. Only a
    /// source that lists the user as holding the app can fail it; any other
    /// source being down does not.
    fn holders(
        &self,
        app: &ConnectorId,
        actor: Actor,
    ) -> impl Future<Output = Result<Vec<ApiHandle>>> + Send;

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
    /// What the web shows: each app or URL server with its status, notices
    /// and whether connecting it goes anywhere. A source's store being down
    /// fails the call.
    fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<Connector>>> + Send;

    /// Who provides each of `apps` for this user: the counted connection's
    /// source, else the source new connections go to. An app with neither
    /// is left out.
    fn providers(
        &self,
        user: &MacroUserIdStr<'static>,
        apps: &[ConnectorId],
    ) -> impl Future<Output = Result<BTreeMap<ConnectorId, Provider>>> + Send;

    /// Whether a new connection to `app` goes anywhere now: it has a
    /// serving row, and that row's source lists its source app. Agent app
    /// pins use this.
    fn connectable(&self, app: &ConnectorId) -> impl Future<Output = Result<bool>> + Send;

    /// Begin connecting an app, or signing in to a server added by URL.
    fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        connecting: ConnectingFor,
    ) -> impl Future<Output = Result<ConnectStep>> + Send;

    /// The connection the user just finished making to an app in a hosted
    /// dialog, as the source the app is placed at recorded it.
    fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> impl Future<Output = Result<Connector>> + Send;

    /// Finish the connect flow `redirect` ends: the source that started it
    /// redeems it, and the answer is whose connection it is and what it
    /// connected. `may_finish` is the accounts the caller may finish a flow
    /// for (the signed-in user and every account they manage), `None` on the
    /// public callback route; a flow for anyone else is not touched.
    /// [`ConnectorsError::UnknownConnect`] when no source started it (for
    /// those accounts).
    fn finish_connect(
        &self,
        may_finish: Option<&[UserId]>,
        redirect: &ConnectRedirect,
    ) -> impl Future<Output = Result<FinishedConnect>> + Send;

    /// Add a server by URL, enabled and optionally configured with static API-key
    /// authentication. A URL the user already has is returned as it stands when
    /// `static_auth` is `None`.
    fn add_server(
        &self,
        user: &MacroUserIdStr<'static>,
        url: ServerUrl,
        name: &str,
        added_by: AddedBy,
        static_auth: Option<StaticServerAuth>,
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

    /// Set or clear static API-key authentication on a custom server added by URL.
    fn set_static_auth(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        auth: Option<StaticServerAuth>,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Remove a connection, and answer what happened at the vendor where its
    /// source can tell (the worst outcome when several sources held it).
    fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> impl Future<Output = Result<Option<VendorRevocation>>> + Send;

    /// The apps `user` held a connection to at a retired source and holds
    /// no working connection to now, by name. Every connection held at a
    /// retired source is otherwise invisible: never listed, counted or
    /// offered. Once the user holds a working connection to one of these
    /// apps, its old connections are deleted (nothing is revoked) and it
    /// leaves the answer.
    fn previous(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<PreviousApp>>> + Send;

    /// Delete every connection `user` holds at a retired source, revoking
    /// nothing: they stop being listed as apps to connect again.
    fn forget_previous(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Remove every connection an agent account holds in every source,
    /// revoking each where its source can, and answer what was removed.
    /// Holding none is not a failure. One that fails to go does not stop the
    /// rest: the answer carries both what went and the failure, and calling
    /// again finishes the job.
    fn remove_all(&self, account: &AgentAccount) -> impl Future<Output = ClosedConnections> + Send;
}

/// How many users [`ApiConnectionsService::holders`] resolves at once.
const HOLDER_RESOLUTIONS_IN_FLIGHT: usize = 8;

/// How often browsing logs rows their source does not list.
const NOT_LISTED_LOG_EVERY: Duration = Duration::from_secs(60);

/// The connection services over every source and the catalog tables. Cheap
/// to clone; built once per process by `integration_catalog`.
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
    /// Every source of the process, with its capabilities.
    sources: SourceSet<Server>,
    /// The `sources` and `integrations` tables.
    catalog: Box<dyn ReadCatalog>,
    /// Where every call through a connection is recorded.
    audit: Arc<dyn AuditSink>,
    /// When browsing last logged rows their source does not list.
    not_listed_logged: Mutex<Option<Instant>>,
}

/// [`CatalogStore`], object-safe (`#[async_trait]`) so [`Connectors`] names
/// no adapter type.
#[async_trait::async_trait]
trait ReadCatalog: Send + Sync {
    async fn read(&self) -> Result<Arc<CatalogTable>, rootcause::Report>;
}

#[async_trait::async_trait]
impl<C: CatalogStore> ReadCatalog for C {
    async fn read(&self) -> Result<Arc<CatalogTable>, rootcause::Report> {
        CatalogStore::read(self).await
    }
}

/// What to do when a source's connections cannot be listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceOutage<'a> {
    /// Answer without it. Safe for tool loading: leaving a source out only
    /// removes connections, and a connection counts only through its own
    /// source.
    Skip,
    /// Fail the call: a listing or API lookup must not report "not
    /// connected" because a store was down.
    Fail,
    /// Resolving a candidate from [`ApiConnectionsService::holders`], which
    /// the named sources listed as holding the app: fail when one of them
    /// cannot list. Answer without any other source: by its own holder
    /// listing it holds no enabled connection to the app, so leaving it out
    /// changes nothing.
    Candidate(&'a [SourceId]),
}

impl SourceOutage<'_> {
    /// Whether the answer may go on without `source`'s listing.
    fn skips(self, source: SourceId) -> bool {
        match self {
            Self::Skip => true,
            Self::Fail => false,
            Self::Candidate(needed) => !needed.contains(&source),
        }
    }
}

/// Everything the rules need for one user.
struct Snapshot<Server> {
    table: Arc<CatalogTable>,
    connections: Vec<Held<Server>>,
}

impl<Server> Snapshot<Server> {
    fn resolve(&self, user: &MacroUserIdStr<'static>, actor: &Actor) -> Resolution<Server> {
        resolve::resolve(user, actor, &self.table, self.connections.clone())
    }
}

/// Where a new connection to an integration goes.
struct Placed<'a, Server: Send + Sync + 'static> {
    /// The source of its serving row.
    registered: &'a Registered<Server>,
    /// The source app connected there: the row's own, or for an endpoint of
    /// another integration, that integration's.
    source_app: SourceAppId,
    /// The integration the new connection is to: the app, or the one it is
    /// an endpoint of.
    integration: ConnectorId,
}

/// Each source's own catalog as one read found it, by source app; `None`
/// for a source that could not be read (or is not registered).
type Listed = HashMap<SourceId, Option<HashMap<SourceAppId, SourceApp>>>;

impl<Runtime: McpRuntime> Connectors<Runtime> {
    /// The services over `sources`, deciding by the catalog tables in
    /// `catalog`, recording every call to `audit`.
    pub fn new(
        sources: SourceSet<Runtime::Server>,
        catalog: impl CatalogStore,
        audit: Arc<dyn AuditSink>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                sources,
                catalog: Box::new(catalog),
                audit,
                not_listed_logged: Mutex::new(None),
            }),
            runtime: PhantomData,
        }
    }

    /// Every source of the process (for the catalog's admin checks and
    /// startup).
    pub fn sources(&self) -> &SourceSet<Runtime::Server> {
        &self.inner.sources
    }

    fn info(&self, source: SourceId) -> Option<SourceInfo> {
        self.inner
            .sources
            .get(source)
            .map(|registered| registered.source().info())
    }

    async fn table(&self) -> Result<Arc<CatalogTable>> {
        Ok(self.inner.catalog.read().await?)
    }

    /// The catalog and the connections of every source that can count for
    /// `sought` (every source for `None`), as far as `outage` lets the
    /// answer go without one.
    async fn snapshot(
        &self,
        user: &MacroUserIdStr<'static>,
        sought: Option<Sought<'_>>,
        outage: SourceOutage<'_>,
    ) -> Result<Snapshot<Runtime::Server>> {
        let table = self.table().await?;
        let connections = self.held(user, &table, sought, outage).await?;
        Ok(Snapshot { table, connections })
    }

    /// The sources whose connections can count for `sought`: those with a
    /// row of the app (an endpoint's parent has a row on the same source),
    /// or the server directory for servers; every source for `None`. A
    /// retired source's connections never count, so it is never read.
    fn reads(
        &self,
        table: &CatalogTable,
        sought: Option<Sought<'_>>,
    ) -> Vec<&Registered<Runtime::Server>> {
        let sources: Vec<&Registered<Runtime::Server>> = match sought {
            None => self.inner.sources.iter().collect(),
            Some(Sought::App(app)) => {
                let sources: BTreeSet<SourceId> =
                    table.rows_of(app).map(|row| row.source).collect();
                sources
                    .into_iter()
                    .filter_map(|source| self.inner.sources.get(source))
                    .collect()
            }
            Some(Sought::Servers) => self.inner.sources.server_directory().into_iter().collect(),
        };
        sources
            .into_iter()
            .filter(|registered| !table.retired(registered.source().info().id))
            .collect()
    }

    /// Every connection `user` holds at a retired source, with its source.
    async fn retired_held(
        &self,
        user: &MacroUserIdStr<'static>,
        table: &CatalogTable,
    ) -> Result<Vec<Held<Runtime::Server>>> {
        let retired = self
            .inner
            .sources
            .iter()
            .filter(|registered| table.retired(registered.source().info().id));
        let listings = futures::future::join_all(retired.map(|registered| async move {
            let source = registered.source().info().id;
            (source, registered.source().connections(user).await)
        }))
        .await;
        let mut connections = Vec::new();
        for (source, listing) in listings {
            connections.extend(
                listing?
                    .into_iter()
                    .map(|connection| Held { source, connection }),
            );
        }
        Ok(connections)
    }

    /// Delete `handles` (each a source's own handle for a connection there)
    /// without revoking anything, and answer how many went. One that fails
    /// is logged and left; the first failure is the error once the rest
    /// went.
    async fn delete_held(
        &self,
        user: &MacroUserIdStr<'static>,
        handles: BTreeSet<(SourceId, ConnectorKey)>,
    ) -> Result<usize> {
        let mut removed = 0;
        let mut failure = None;
        for (source, handle) in handles {
            let Some(registered) = self.inner.sources.get(source) else {
                continue;
            };
            match registered
                .source()
                .remove(user, &handle, RemoveMode::BestEffort)
                .await
                .map_err(refusal_error)
            {
                Ok(_) | Err(ConnectorsError::NotFound(_)) => removed += 1,
                Err(error) => {
                    tracing::warn!(source = %source, key = %handle, error = ?error, "could not delete a connection at a retired source");
                    failure.get_or_insert(error);
                }
            }
        }
        match failure {
            None => Ok(removed),
            Some(error) => Err(error),
        }
    }

    /// Every connection the user holds in the sources that can count for
    /// `sought`.
    async fn held(
        &self,
        user: &MacroUserIdStr<'static>,
        table: &CatalogTable,
        sought: Option<Sought<'_>>,
        outage: SourceOutage<'_>,
    ) -> Result<Vec<Held<Runtime::Server>>> {
        let listings = futures::future::join_all(self.reads(table, sought).into_iter().map(
            |registered| async move {
                let source = registered.source().info().id;
                (source, registered.source().connections(user).await)
            },
        ))
        .await;

        let mut connections = Vec::new();
        for (source, listing) in listings {
            match listing {
                Ok(held) => connections.extend(
                    held.into_iter()
                        .map(|connection| Held { source, connection }),
                ),
                Err(error) if outage.skips(source) => {
                    tracing::warn!(source = %source, error = ?error, "could not list a source's connections; answering without it");
                }
                Err(error) => return Err(error.into()),
            }
        }

        Ok(connections)
    }

    /// Each of `sources`' own catalogs, read together. One that can't be
    /// read is `None`, and logged.
    async fn listed(&self, sources: BTreeSet<SourceId>) -> Listed {
        let reads = futures::future::join_all(sources.into_iter().map(|source| async move {
            let Some(registered) = self.inner.sources.get(source) else {
                return (source, None);
            };
            let apps = registered
                .source()
                .apps()
                .await
                .inspect_err(|error| tracing::warn!(source = %source, error = ?error, "could not read a source's catalog"))
                .ok()
                .map(|apps| apps.into_iter().map(|app| (app.id.clone(), app)).collect());
            (source, apps)
        }))
        .await;
        reads.into_iter().collect()
    }

    /// Where a new connection to `app` goes: the source of its serving row,
    /// and the source app connected there.
    /// [`ConnectorsError::UnknownApp`] when no row serves it.
    async fn place(&self, app: &ConnectorId) -> Result<Placed<'_, Runtime::Server>> {
        let table = self.table().await?;
        let unknown = || ConnectorsError::UnknownApp(app.clone());
        let row = table.serving(app).ok_or_else(unknown)?;
        let registered = self.inner.sources.get(row.source).ok_or_else(unknown)?;
        let (integration, source_app) = match &row.part_of {
            None => (row.integration.clone(), row.source_app.clone()),
            Some(parent) => {
                let parent_row = table.row(parent, row.source).ok_or_else(unknown)?;
                (parent.clone(), parent_row.source_app.clone())
            }
        };
        Ok(Placed {
            registered,
            source_app,
            integration,
        })
    }

    /// The upstream an app's serving source addresses a user at who holds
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
        let placed = self.place(app).await?;
        let Some(address) = placed.registered.unconnected_capability() else {
            return Err(ConnectorsError::NotFound(key.clone()));
        };
        address
            .address(permitted.user(), &placed.source_app)
            .await
            .map_err(refusal_error)?
            .ok_or_else(|| ConnectorsError::NotFound(key.clone()))
    }

    /// Every connection the user holds that is to `key`, each as its source
    /// and the source's own handle. A connection at an address several apps
    /// share is to every app there. Empty when none is.
    async fn holding_any(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Vec<(SourceId, ConnectorKey)>> {
        let snapshot = self.snapshot(user, None, SourceOutage::Fail).await?;
        let mut holding: Vec<(SourceId, ConnectorKey)> = Vec::new();
        for held in &snapshot.connections {
            let to_key = resolve::identify(&snapshot.table, held.source, &held.connection)
                .iter()
                .any(|(identified, _)| identified == key);
            let entry = (held.source, held.connection.key.clone());
            if to_key && !holding.contains(&entry) {
                holding.push(entry);
            }
        }
        Ok(holding)
    }

    /// [`Self::holding_any`], [`ConnectorsError::NotFound`] when none is.
    async fn holding(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Vec<(&Registered<Runtime::Server>, ConnectorKey)>> {
        let holding: Vec<_> = self
            .holding_any(user, key)
            .await?
            .into_iter()
            .filter_map(|(source, held)| Some((self.inner.sources.get(source)?, held)))
            .collect();
        match holding.is_empty() {
            true => Err(ConnectorsError::NotFound(key.clone())),
            false => Ok(holding),
        }
    }

    /// The user's API access to `app`, as far as `outage` lets the answer
    /// go without a source.
    async fn api_handle(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        outage: SourceOutage<'_>,
        actor: &Actor,
    ) -> Result<Option<ApiHandle>> {
        // Only the sources that can count for `app`: a background sync asks
        // this for every holder of its app.
        let snapshot = self.snapshot(user, Some(Sought::App(app)), outage).await?;
        let api = snapshot.resolve(user, actor).api;
        Ok(resolve::api_access(api, app, snapshot.table.part_of(app)))
    }

    /// The user's listing, as [`ConnectionManagementService::list`] answers.
    async fn listing(
        &self,
        user: &MacroUserIdStr<'static>,
        snapshot: &Snapshot<Runtime::Server>,
    ) -> Vec<Connector> {
        let table = &snapshot.table;
        let resolution = snapshot.resolve(user, &Actor::User);

        // A connection the rules don't count still shows, as not connected,
        // where its integration is served, so the user sees why and can
        // connect it the way that counts.
        let mut uncounted: BTreeMap<ConnectorKey, (String, &IntegrationRow)> = BTreeMap::new();
        for held in &snapshot.connections {
            for (key, row) in resolve::identify(table, held.source, &held.connection) {
                let ConnectorKey::App(app) = &key else {
                    continue;
                };
                if row.is_some() || resolution.through.contains_key(&key) {
                    continue;
                }
                if let Some(serving) = table.serving(app) {
                    uncounted
                        .entry(key)
                        .or_insert_with(|| (held.connection.name.clone(), serving));
                }
            }
        }

        // The source catalogs the entries need: each counted row's (its
        // icon) and each app's serving row's (whether it is connectable).
        let mut sources: BTreeSet<SourceId> = BTreeSet::new();
        for (key, through) in &resolution.through {
            if let Some(row) = &through.row {
                sources.insert(row.source);
            }
            if let ConnectorKey::App(app) = key
                && let Some(serving) = table.serving(app)
            {
                sources.insert(serving.source);
            }
        }
        sources.extend(uncounted.values().map(|(_, serving)| serving.source));
        let listed = self.listed(sources).await;
        let lookup = |row: &IntegrationRow| -> Option<&SourceApp> {
            listed
                .get(&row.source)
                .and_then(Option::as_ref)
                .and_then(|apps| apps.get(&row.source_app))
        };
        // A serving row its source does not list is not connectable; one
        // whose source's catalog can't be read is taken as listed.
        let connectable = |app: &ConnectorId| -> bool {
            table.serving(app).is_some_and(|row| {
                match listed.get(&row.source).and_then(Option::as_ref) {
                    Some(apps) => apps.contains_key(&row.source_app),
                    None => true,
                }
            })
        };

        let mut listing: BTreeMap<ConnectorKey, Connector> = BTreeMap::new();
        for resolved in resolution.mcp.resolved() {
            let Some(through) = resolution.through.get(&resolved.key) else {
                continue;
            };
            let Some(info) = self.info(through.source) else {
                continue;
            };
            let row = through.row.as_ref();
            let (connectable, icon) = match &resolved.key {
                ConnectorKey::App(app) => (
                    connectable(app),
                    row.and_then(lookup).map(SourceApp::shown_icon),
                ),
                ConnectorKey::Server(_) => (
                    true,
                    snapshot
                        .connections
                        .iter()
                        .find(|held| held.connection.key == resolved.key)
                        .and_then(|held| held.connection.icon.as_ref())
                        .map(|icon| icon.as_str().to_owned()),
                ),
            };
            listing.insert(
                resolved.key.clone(),
                Connector::new(
                    resolved.key.clone(),
                    resolved.name.clone(),
                    resolved.status,
                    connectable,
                    resolved.surfaces,
                    info.provider,
                )
                .needing_more_access(resolved.needs_more_access)
                .with_notices(row.map(|row| table.notices(row)).unwrap_or_default())
                .with_icon(icon)
                .with_auth(resolved.auth.clone()),
            );
        }
        for (key, (name, serving)) in uncounted {
            let ConnectorKey::App(app) = &key else {
                continue;
            };
            let Some(info) = self.info(serving.source) else {
                continue;
            };
            let listed_app = lookup(serving);
            let surfaces =
                listed_app.map_or_else(Surfaces::default, |listed| listed.surfaces(info.api));
            let icon = listed_app.map(SourceApp::shown_icon);
            let connectable = connectable(app);
            listing.insert(
                key.clone(),
                Connector::new(
                    key,
                    name,
                    Status::NotConnected,
                    connectable,
                    surfaces,
                    info.provider,
                )
                .with_icon(icon),
            );
        }

        listing.into_values().collect()
    }

    /// What `handle`, held at `source` (any source when `None`) as the
    /// source's handle, connects for `user`, as their listing shows it:
    /// every key the connection is to.
    async fn connected(
        &self,
        user: &MacroUserIdStr<'static>,
        source: Option<SourceId>,
        handle: &ConnectorKey,
    ) -> Result<Vec<Connector>> {
        // Another source being down cannot change whether this connection
        // counts, so the answer does not wait on it.
        let snapshot = self.snapshot(user, None, SourceOutage::Skip).await?;
        let keys: Vec<ConnectorKey> = snapshot
            .connections
            .iter()
            .filter(|held| {
                source.is_none_or(|source| held.source == source) && held.connection.key == *handle
            })
            .flat_map(|held| resolve::identify(&snapshot.table, held.source, &held.connection))
            .map(|(key, _)| key)
            .collect();
        let connectors: Vec<Connector> = self
            .listing(user, &snapshot)
            .await
            .into_iter()
            .filter(|connector| keys.contains(connector.key()))
            .collect();
        match connectors.is_empty() {
            true => Err(ConnectorsError::NotFound(handle.clone())),
            false => Ok(connectors),
        }
    }

    /// The catalog entry for `integration` through `row`: named as the
    /// catalog names it (`named`), else as its source's catalog lists it,
    /// else by its id in words; with its source's other display data where
    /// that catalog lists it.
    fn entry(
        integration: &ConnectorId,
        named: Option<&IntegrationApp>,
        info: SourceInfo,
        listed: Option<&SourceApp>,
        availability: Availability,
        notices: Vec<Notice>,
    ) -> CatalogApp {
        CatalogApp {
            id: integration.clone(),
            name: named
                .map(|app| app.name.clone())
                .or_else(|| listed.and_then(|app| app.name.clone()))
                .unwrap_or_else(|| integration.display_name()),
            description: named
                .and_then(|app| app.description.clone())
                .or_else(|| listed.and_then(|app| app.description.clone())),
            icon_url: named
                .and_then(|app| app.icon.as_ref())
                .map(|icon| icon.as_str().to_owned())
                .or_else(|| listed.map(SourceApp::shown_icon)),
            categories: listed.map(|app| app.categories.clone()).unwrap_or_default(),
            products: listed.map(|app| app.products.clone()).unwrap_or_default(),
            surfaces: listed.map(|app| app.surfaces(info.api)),
            availability,
            notices,
            provider: info.provider,
        }
    }

    /// The integrations `user` holds a connection to through a catalog row,
    /// whatever that row's status, among the sources `sought` reads (every
    /// source for `None`). A source that cannot list is left out.
    async fn held_integrations(
        &self,
        user: &MacroUserIdStr<'static>,
        sought: Option<Sought<'_>>,
    ) -> Result<BTreeSet<ConnectorId>> {
        let snapshot = self.snapshot(user, sought, SourceOutage::Skip).await?;
        Ok(snapshot
            .connections
            .iter()
            .flat_map(|held| resolve::identify(&snapshot.table, held.source, &held.connection))
            .filter_map(|(key, row)| match key {
                ConnectorKey::App(app) if row.is_some() => Some(app),
                _ => None,
            })
            .collect())
    }

    /// Every catalog entry, by name, and whether a source's catalog could
    /// not be read (its served apps left out). A serving row its source
    /// does not list now is not offered (counted, and logged at most once
    /// a minute); an endpoint of another integration is never listed alone.
    async fn browse(&self) -> Result<(Vec<CatalogApp>, bool)> {
        let table = self.table().await?;
        let sources: BTreeSet<SourceId> = table.rows().iter().map(|row| row.source).collect();
        let listed = self.listed(sources).await;

        let mut incomplete = false;
        let mut not_listed = 0_usize;
        let mut apps = Vec::new();
        for integration in table.integrations() {
            let (row, availability, notices) = match table.offer(integration) {
                Offer::Unlisted => continue,
                Offer::Connectable { row, notice } => {
                    (row, Availability::Available, notice.into_iter().collect())
                }
                Offer::NotOffered { row, notice } => (row, Availability::Unavailable, vec![notice]),
            };
            if row.part_of.is_some() {
                continue;
            }
            let Some(info) = self.info(row.source) else {
                not_listed += 1;
                continue;
            };
            let catalog = listed.get(&row.source).and_then(Option::as_ref);
            let source_app = catalog.and_then(|apps| apps.get(&row.source_app));
            if availability == Availability::Available {
                if catalog.is_none() {
                    incomplete = true;
                    continue;
                }
                if source_app.is_none() {
                    not_listed += 1;
                    continue;
                }
            }
            apps.push(Self::entry(
                integration,
                table.app(integration),
                info,
                source_app,
                availability,
                notices,
            ));
        }
        self.log_not_listed(not_listed);

        apps.sort_by(|left, right| {
            (left.name.to_lowercase(), &left.id).cmp(&(right.name.to_lowercase(), &right.id))
        });
        let span = tracing::Span::current();
        span.record("not_listed", not_listed);
        Ok((apps, incomplete))
    }

    /// Log serving rows their source does not list, at most once a minute.
    fn log_not_listed(&self, not_listed: usize) {
        if not_listed == 0 {
            return;
        }
        let mut logged = self
            .inner
            .not_listed_logged
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if logged.is_some_and(|at| at.elapsed() < NOT_LISTED_LOG_EVERY) {
            return;
        }
        *logged = Some(Instant::now());
        tracing::warn!(
            rows = not_listed,
            "catalog serving rows whose source does not list their app now are not offered"
        );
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
        // Only a connect is refused this way, and its caller names the key.
        SourceRefusal::SignedInAccountOnly => ConnectorsError::Internal(report),
        SourceRefusal::InvalidServerAuth(error) => ConnectorsError::InvalidServerAuth(error),
        SourceRefusal::OAuthNotSupported => ConnectorsError::OAuthNotSupported,
    }
}

impl<Runtime: McpRuntime> McpConnectionsService for Connectors<Runtime> {
    type Server = Runtime::Server;
    type Tools = Runtime::Tools;

    #[tracing::instrument(name = "connectors.mcp_connections", skip_all, err, fields(actor = actor.kind(), connections = tracing::field::Empty))]
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
        actor: Actor,
    ) -> Result<McpConnections<Runtime::Server>> {
        let snapshot = self.snapshot(user, None, SourceOutage::Skip).await?;
        let connections = snapshot.resolve(user, &actor).mcp;
        tracing::Span::current().record("connections", connections.handles().count());

        Ok(connections)
    }

    #[tracing::instrument(name = "connectors.mcp_connections_to", skip_all, err, fields(?sought, actor = actor.kind(), connections = tracing::field::Empty))]
    async fn connections_to(
        &self,
        user: &MacroUserIdStr<'static>,
        sought: Sought<'_>,
        actor: Actor,
    ) -> Result<McpConnections<Runtime::Server>> {
        let snapshot = self
            .snapshot(user, Some(sought), SourceOutage::Skip)
            .await?;
        let connections = snapshot.resolve(user, &actor).mcp;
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
                .unwrap_or_default()
                .into_iter()
                .map(|dialed| {
                    let (name, endpoint) = match dialed.server {
                        Some(server) => (
                            format!("{} {server}", handle.name()),
                            Endpoint::McpServer(server.as_str().to_owned()),
                        ),
                        None => (handle.name().to_owned(), Endpoint::Mcp),
                    };
                    DialedServer {
                        name,
                        client: dialed.session.value,
                        scope: handle.scope(endpoint),
                        by: dialed.session.by,
                    }
                })
                .collect::<Vec<_>>()
        });
        let servers: Vec<DialedServer<Runtime::Server>> = futures::future::join_all(dials)
            .await
            .into_iter()
            .flatten()
            .collect();
        tracing::Span::current().record("dialed", servers.len());

        Runtime::assemble(servers, Arc::clone(&self.inner.audit)).await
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
    #[tracing::instrument(name = "connectors.api_connection", skip(self, user, actor), fields(actor = actor.kind()), err)]
    async fn connection(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        actor: Actor,
    ) -> Result<Option<ApiHandle>> {
        self.api_handle(user, app, SourceOutage::Fail, &actor).await
    }

    #[tracing::instrument(name = "connectors.api_holders", skip(self, actor), err, fields(actor = actor.kind(), candidates = tracing::field::Empty, holders = tracing::field::Empty))]
    async fn holders(&self, app: &ConnectorId, actor: Actor) -> Result<Vec<ApiHandle>> {
        // Every source's holders are only candidates: each user's own
        // resolution decides whether their counted connection gives API.
        // Each source with a row of the app that registered holders is
        // asked for its source apps (an endpoint's parent's too, whose
        // connection serves it). Rows are complete, so no other source holds
        // a connection that could count.
        let table = self.table().await?;
        let mut asked: BTreeMap<SourceId, BTreeSet<SourceAppId>> = BTreeMap::new();
        for row in table.rows_of(app) {
            let apps = asked.entry(row.source).or_default();
            apps.insert(row.source_app.clone());
            if let Some(parent) = row
                .part_of
                .as_ref()
                .and_then(|parent| table.row(parent, row.source))
            {
                apps.insert(parent.source_app.clone());
            }
        }
        let listings = futures::future::join_all(asked.into_iter().filter_map(|(id, apps)| {
            let holders = self.inner.sources.get(id)?.holders_capability()?;
            Some(async move {
                let apps: Vec<SourceAppId> = apps.into_iter().collect();
                (id, holders.holders(&apps).await)
            })
        }))
        .await;
        // Each candidate once, with every source that listed them.
        let mut candidates: Vec<(MacroUserIdStr<'static>, Vec<SourceId>)> = Vec::new();
        let mut index: HashMap<MacroUserIdStr<'static>, usize> = HashMap::new();
        for (id, listing) in listings {
            for user in listing? {
                if let Some((_, sources)) = index.get(&user).and_then(|&at| candidates.get_mut(at))
                {
                    sources.push(id);
                } else {
                    index.insert(user.clone(), candidates.len());
                    candidates.push((user, vec![id]));
                }
            }
        }

        // A few users at a time. One user's failure fails the call: leaving
        // them out would read as their connection being gone.
        let mut holders = Vec::new();
        for batch in candidates.chunks(HOLDER_RESOLUTIONS_IN_FLIGHT) {
            let answers = futures::future::join_all(batch.iter().map(|(user, sources)| {
                self.api_handle(user, app, SourceOutage::Candidate(sources), &actor)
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

    #[tracing::instrument(name = "connectors.api_call", skip_all, err, fields(app = %connection.app(), actor = connection.actor().kind(), source = tracing::field::Empty, source_app = tracing::field::Empty, connection = tracing::field::Empty, upstream_request_id = tracing::field::Empty, status = tracing::field::Empty))]
    async fn call(&self, connection: &ApiHandle, request: ApiRequest) -> Result<ApiResponse> {
        let audited = self.audited(connection, &request);
        let answer = connection.connection().call(request).await;
        audited.record(answer, |response| response.status)
    }

    #[tracing::instrument(name = "connectors.api_call_bytes", skip_all, err, fields(app = %connection.app(), actor = connection.actor().kind(), bytes = tracing::field::Empty, source = tracing::field::Empty, source_app = tracing::field::Empty, connection = tracing::field::Empty, upstream_request_id = tracing::field::Empty, status = tracing::field::Empty))]
    async fn call_bytes(
        &self,
        connection: &ApiHandle,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse> {
        let audited = self.audited(connection, &request);
        let answer = connection.connection().call_bytes(request, limit).await;
        let response = audited.record(answer, |response| response.status)?;
        tracing::Span::current().record("bytes", response.body.len());
        Ok(response)
    }
}

impl<Runtime: McpRuntime> Connectors<Runtime> {
    /// One API call about to go through `connection`, to record once it
    /// answers.
    fn audited(&self, connection: &ApiHandle, request: &ApiRequest) -> AuditedCall<'_> {
        AuditedCall {
            sink: self.inner.audit.as_ref(),
            scope: CallScope::new(
                connection.user(),
                connection.actor().clone(),
                &ConnectorKey::App(connection.app().clone()),
                Endpoint::Api,
            ),
            method: request.method.to_string(),
            path: api_path(&request.url),
            started: std::time::Instant::now(),
        }
    }
}

/// An API call in flight: what its record holds before it answers.
struct AuditedCall<'a> {
    sink: &'a dyn AuditSink,
    scope: CallScope,
    method: String,
    path: String,
    started: std::time::Instant,
}

impl AuditedCall<'_> {
    /// Record the call's answer once, with who served it, on the sink and on
    /// the current span, and answer it as the service does.
    fn record<T>(
        self,
        answer: crate::served::ServedResult<T>,
        status: impl Fn(&T) -> http::StatusCode,
    ) -> Result<T> {
        let (by, recorded) = match &answer {
            Ok(Served { value, by }) => (by, CallStatus::Http(status(value).as_u16())),
            Err(Served { by, .. }) => (by, CallStatus::Failed),
        };
        record_served_by(by);
        tracing::Span::current().record("status", tracing::field::display(recorded));
        self.sink.record(self.scope.served(
            by.clone(),
            self.method,
            self.path,
            recorded,
            self.started.elapsed(),
        ));
        match answer {
            Ok(served) => Ok(served.value),
            Err(served) => Err(refusal_error(served.value)),
        }
    }
}

/// Who served the call, on the current span.
fn record_served_by(by: &ServedBy) {
    let span = tracing::Span::current();
    span.record("source", by.source.as_str());
    span.record("source_app", by.app.as_str());
    span.record("connection", by.connection.as_str());
    if let Some(id) = &by.upstream_request_id {
        span.record("upstream_request_id", id.as_str());
    }
}

impl<Runtime: McpRuntime> ConnectionManagementService for Connectors<Runtime> {
    #[tracing::instrument(name = "connectors.list", skip_all, err, fields(connectors = tracing::field::Empty))]
    async fn list(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<Connector>> {
        let snapshot = self.snapshot(user, None, SourceOutage::Fail).await?;
        let listing = self.listing(user, &snapshot).await;
        tracing::Span::current().record("connectors", listing.len());

        Ok(listing)
    }

    #[tracing::instrument(name = "connectors.providers", skip(self, user), fields(apps = apps.len()), err)]
    async fn providers(
        &self,
        user: &MacroUserIdStr<'static>,
        apps: &[ConnectorId],
    ) -> Result<BTreeMap<ConnectorId, Provider>> {
        let snapshot = self.snapshot(user, None, SourceOutage::Skip).await?;
        let resolution = snapshot.resolve(user, &Actor::User);
        Ok(apps
            .iter()
            .filter_map(|app| {
                let key = ConnectorKey::App(app.clone());
                let counted = resolution.through.get(&key).map(|through| through.source);
                let source =
                    counted.or_else(|| snapshot.table.serving(app).map(|row| row.source))?;
                Some((app.clone(), self.info(source)?.provider))
            })
            .collect())
    }

    #[tracing::instrument(name = "connectors.connectable", skip(self), err)]
    async fn connectable(&self, app: &ConnectorId) -> Result<bool> {
        // A legacy product id is read as its integration by whoever took it
        // in (`ConnectorId::from_legacy`); one that reaches here is refused.
        if app.is_legacy_product() {
            return Ok(false);
        }
        let table = self.table().await?;
        let Some(row) = table.serving(app) else {
            return Ok(false);
        };
        let Some(registered) = self.inner.sources.get(row.source) else {
            return Ok(false);
        };
        let apps = registered.source().apps().await?;
        Ok(apps.iter().any(|listed| listed.id == row.source_app))
    }

    #[tracing::instrument(name = "connectors.start_connect", skip(self, user), err)]
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        connecting: ConnectingFor,
    ) -> Result<ConnectStep> {
        let (registered, source_app) = match key {
            // The source already holding the server, else the one keeping
            // servers added by URL.
            ConnectorKey::Server(_) => {
                let holder = self
                    .holding_any(user, key)
                    .await?
                    .into_iter()
                    .find_map(|(source, _)| self.inner.sources.get(source));
                let registered = holder
                    .or_else(|| self.inner.sources.server_directory())
                    .ok_or_else(|| ConnectorsError::NotFound(key.clone()))?;
                (registered, None)
            }
            ConnectorKey::App(app) => {
                let placed = self.place(app).await?;
                (placed.registered, Some(placed.source_app))
            }
        };
        let target = match (key, &source_app) {
            (ConnectorKey::Server(url), _) => ConnectTarget::Server(url),
            (ConnectorKey::App(_), Some(source_app)) => ConnectTarget::App(source_app),
            (ConnectorKey::App(app), None) => {
                return Err(ConnectorsError::UnknownApp(app.clone()));
            }
        };

        registered
            .source()
            .connect(ConnectRequest {
                user,
                target,
                connecting,
            })
            .await
            .map_err(|report| {
                let signed_in_only = matches!(
                    report.downcast_current_context::<SourceRefusal>(),
                    Some(SourceRefusal::SignedInAccountOnly)
                );
                match signed_in_only {
                    true => ConnectorsError::SignedInAccountOnly(key.clone()),
                    false => refusal_error(report),
                }
            })
    }

    #[tracing::instrument(name = "connectors.complete_connect", skip(self, user), err)]
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Connector> {
        let placed = self.place(app).await?;
        let source = placed.registered.source().info().id;
        let finished = placed
            .registered
            .source()
            .finish(Finish::Returned {
                user,
                app: &placed.source_app,
            })
            .await
            .map_err(refusal_error)?
            .ok_or(ConnectorsError::UnknownConnect)?;

        let key = ConnectorKey::App(placed.integration);
        self.connected(user, Some(source), &finished.key)
            .await?
            .into_iter()
            .find(|connector| *connector.key() == key)
            .ok_or(ConnectorsError::NotFound(key))
    }

    #[tracing::instrument(name = "connectors.finish_connect", skip_all, fields(source = tracing::field::Empty, connectors = tracing::field::Empty), err)]
    async fn finish_connect(
        &self,
        may_finish: Option<&[UserId]>,
        redirect: &ConnectRedirect,
    ) -> Result<FinishedConnect> {
        // One at a time: only the source that started the flow redeems it,
        // and the others answer that it is not theirs without touching it.
        let mut finished = None;
        for registered in self.inner.sources.iter() {
            let answer = registered
                .source()
                .finish(Finish::Redirect {
                    redirect,
                    may_finish,
                })
                .await
                .map_err(refusal_error)?;
            if let Some(answer) = answer {
                finished = Some((registered.source().info().id, answer));
                break;
            }
        }
        let (source, finished) = finished.ok_or(ConnectorsError::UnknownConnect)?;
        let span = tracing::Span::current();
        span.record("source", source.as_str());

        let connectors = self
            .connected(&finished.user, Some(source), &finished.key)
            .await?;
        span.record("connectors", connectors.len());
        Ok(FinishedConnect::new(finished.user, connectors))
    }

    #[tracing::instrument(
        name = "connectors.add_server",
        skip(self, user, name, static_auth),
        err
    )]
    async fn add_server(
        &self,
        user: &MacroUserIdStr<'static>,
        url: ServerUrl,
        name: &str,
        added_by: AddedBy,
        static_auth: Option<StaticServerAuth>,
    ) -> Result<Connector> {
        if name.trim().is_empty() {
            return Err(ConnectorsError::EmptyName);
        }
        let not_found = || ConnectorsError::NotFound(ConnectorKey::Server(url.clone()));
        let registered = self
            .inner
            .sources
            .server_directory()
            .ok_or_else(not_found)?;
        let directory = registered.servers_capability().ok_or_else(not_found)?;
        let added = directory
            .add_server(user, &url, name, added_by, static_auth)
            .await
            .map_err(refusal_error)?;

        // A server at an address a row backs is that app, not a server
        // added by URL, and the source listing it may be another one than
        // the directory that stored it (a built-in server's).
        let connected = self.connected(user, None, &added.key).await?;
        connected
            .iter()
            .find(|connector| matches!(connector.key(), ConnectorKey::App(_)))
            .or_else(|| connected.first())
            .cloned()
            .ok_or_else(not_found)
    }

    #[tracing::instrument(name = "connectors.set_enabled", skip(self, user), err)]
    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> Result<()> {
        let change = ConnectionChange::Enabled(enabled);
        for (registered, handle) in self.holding(user, key).await? {
            registered
                .source()
                .update(user, &handle, &change)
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
        let change = ConnectionChange::Name(name.to_owned());
        for (registered, handle) in self.holding(user, key).await? {
            registered
                .source()
                .update(user, &handle, &change)
                .await
                .map_err(refusal_error)?;
        }

        Ok(())
    }

    #[tracing::instrument(name = "connectors.set_static_auth", skip(self, user, auth), err)]
    async fn set_static_auth(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        auth: Option<StaticServerAuth>,
    ) -> Result<()> {
        if !matches!(key, ConnectorKey::Server(_)) {
            return Err(ConnectorsError::InvalidServerAuth(
                InvalidServerAuth::UnsupportedForApp,
            ));
        }
        let change = ConnectionChange::StaticAuth(auth);
        for (registered, handle) in self.holding(user, key).await? {
            registered
                .source()
                .update(user, &handle, &change)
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
        for (registered, handle) in self.holding(user, key).await? {
            let removal = registered
                .source()
                .remove(user, &handle, RemoveMode::BestEffort)
                .await
                .map_err(refusal_error)?;
            outcome = outcome.max(removal.revocation);
        }

        Ok(outcome)
    }

    #[tracing::instrument(name = "connectors.previous", skip_all, err, fields(apps = tracing::field::Empty, resolved = tracing::field::Empty))]
    async fn previous(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<PreviousApp>> {
        let table = self.table().await?;
        let held = self.retired_held(user, &table).await?;

        // Each app a retired connection was to, as the integration a user
        // connects to reach it, with every handle holding it and the row it
        // was held through (its icon when nothing serves it now).
        let mut lost: BTreeMap<ConnectorId, (BTreeSet<(SourceId, ConnectorKey)>, IntegrationRow)> =
            BTreeMap::new();
        for held in &held {
            for (key, row) in resolve::identify(&table, held.source, &held.connection) {
                let (ConnectorKey::App(app), Some(row)) = (key, row) else {
                    continue;
                };
                let app = table.connected_through(&app).clone();
                lost.entry(app)
                    .or_insert_with(|| (BTreeSet::new(), row.clone()))
                    .0
                    .insert((held.source, held.connection.key.clone()));
            }
        }
        if lost.is_empty() {
            tracing::Span::current()
                .record("apps", 0)
                .record("resolved", 0);
            return Ok(Vec::new());
        }

        // An app the user holds a working connection to now is resolved:
        // its old connections go.
        let snapshot = self.snapshot(user, None, SourceOutage::Fail).await?;
        let connections = snapshot.resolve(user, &Actor::User).mcp;
        let (resolved, lost): (BTreeMap<_, _>, BTreeMap<_, _>) =
            lost.into_iter().partition(|(app, _)| {
                connections.status(&ConnectorKey::App(app.clone())) == Status::Connected
            });
        let resolved_count = resolved.len();
        let handles: BTreeSet<(SourceId, ConnectorKey)> = resolved
            .into_values()
            .flat_map(|(handles, _)| handles)
            .collect();
        if !handles.is_empty()
            && let Err(error) = self.delete_held(user, handles).await
        {
            tracing::warn!(error = ?error, "could not delete every resolved connection at a retired source; trying again on the next read");
        }

        let mut sources: BTreeSet<SourceId> = BTreeSet::new();
        for (app, (_, held_row)) in &lost {
            sources.insert(held_row.source);
            if let Some(serving) = table.serving(app) {
                sources.insert(serving.source);
            }
        }
        let listed = self.listed(sources).await;
        let lookup = |row: &IntegrationRow| -> Option<&SourceApp> {
            listed
                .get(&row.source)
                .and_then(Option::as_ref)
                .and_then(|apps| apps.get(&row.source_app))
        };

        let mut apps: Vec<PreviousApp> = lost
            .into_iter()
            .map(|(app, (_, held_row))| {
                let serving = table.serving(&app);
                // A serving row its source does not list is not connectable;
                // one whose source's catalog can't be read is taken as listed.
                let connectable = serving.is_some_and(|row| {
                    match listed.get(&row.source).and_then(Option::as_ref) {
                        Some(apps) => apps.contains_key(&row.source_app),
                        None => true,
                    }
                });
                let named = table.app(&app);
                let shown = serving.and_then(lookup).or_else(|| {
                    // The held row names the app itself, not an endpoint.
                    (held_row.integration == app)
                        .then(|| lookup(&held_row))
                        .flatten()
                });
                PreviousApp {
                    name: named
                        .map(|named| named.name.clone())
                        .or_else(|| shown.and_then(|listed| listed.name.clone()))
                        .unwrap_or_else(|| app.display_name()),
                    icon_url: named
                        .and_then(|named| named.icon.as_ref())
                        .map(|icon| icon.as_str().to_owned())
                        .or_else(|| shown.map(SourceApp::shown_icon)),
                    connectable,
                    app,
                }
            })
            .collect();
        apps.sort_by(|left, right| {
            (left.name.to_lowercase(), &left.app).cmp(&(right.name.to_lowercase(), &right.app))
        });
        tracing::Span::current()
            .record("apps", apps.len())
            .record("resolved", resolved_count);
        Ok(apps)
    }

    #[tracing::instrument(name = "connectors.forget_previous", skip_all, err, fields(removed = tracing::field::Empty))]
    async fn forget_previous(&self, user: &MacroUserIdStr<'static>) -> Result<()> {
        let table = self.table().await?;
        let handles = self
            .retired_held(user, &table)
            .await?
            .into_iter()
            .map(|held| (held.source, held.connection.key))
            .collect();
        let removed = self.delete_held(user, handles).await?;
        tracing::Span::current().record("removed", removed);
        Ok(())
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
        for registered in self.inner.sources.iter() {
            let source = registered.source();
            let id = source.info().id;
            let held = match source.connections(user).await {
                Ok(held) => held,
                Err(error) => {
                    tracing::warn!(source = %id, error = ?error, "could not list a source's connections to remove them");
                    failed += 1;
                    failure.get_or_insert(refusal_error(error));
                    continue;
                }
            };
            for connection in held {
                match source
                    .remove(user, &connection.key, RemoveMode::MustRevoke)
                    .await
                    .map_err(refusal_error)
                {
                    Ok(_) => removed.push(connection.key),
                    // Gone between listing and removing it: what was wanted.
                    Err(ConnectorsError::NotFound(_)) => {}
                    Err(error) => {
                        tracing::warn!(source = %id, key = %connection.key, error = ?error, "could not remove a connection");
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

impl<Runtime: McpRuntime> ConnectorCatalogService for Connectors<Runtime> {
    #[tracing::instrument(name = "connectors.catalog_search", skip(self, user, search), err, fields(apps = tracing::field::Empty, incomplete = tracing::field::Empty, not_listed = tracing::field::Empty, hidden = tracing::field::Empty))]
    async fn search(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<CatalogPage> {
        let search = search.map(str::trim).filter(|search| !search.is_empty());
        let limit = limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE);
        let (mut apps, incomplete) = self.browse().await?;
        // An integration nothing serves is listed only to a user who holds
        // a connection to it.
        if apps
            .iter()
            .any(|app| app.availability == Availability::Unavailable)
        {
            let held = self.held_integrations(user, None).await?;
            let before = apps.len();
            apps.retain(|app| {
                app.availability == Availability::Available || held.contains(&app.id)
            });
            tracing::Span::current().record("hidden", before - apps.len());
        }
        let mut page = page(apps, search, cursor, limit)?;
        page.incomplete = incomplete;
        tracing::Span::current()
            .record("apps", page.apps.len())
            .record("incomplete", page.incomplete);

        Ok(page)
    }

    #[tracing::instrument(name = "connectors.catalog_inspect", skip(self, user), err, fields(not_listed = tracing::field::Empty))]
    async fn inspect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<AppDetails>> {
        let (apps, incomplete) = self.browse().await?;
        let Some(entry) = apps.into_iter().find(|listed| listed.id == *app) else {
            // Not knowing whether a source lists it is not a miss.
            return match incomplete {
                true => Err(rootcause::report!("a source's catalog could not be read").into()),
                false => Ok(None),
            };
        };
        // An integration nothing serves is listed only to a user who holds
        // a connection to it.
        if entry.availability == Availability::Unavailable
            && !self
                .held_integrations(user, Some(Sought::App(app)))
                .await?
                .contains(&entry.id)
        {
            return Ok(None);
        }
        let status = self
            .connections_to(user, Sought::App(app), Actor::User)
            .await?
            .status(&ConnectorKey::App(entry.id.clone()));

        Ok(Some(AppDetails {
            app: entry,
            status,
            tools: Vec::new(),
            tools_truncated: false,
        }))
    }
}
