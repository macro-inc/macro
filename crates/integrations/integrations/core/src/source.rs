//! The source contract: what a source of connections declares about
//! itself, the seven methods every source implements, the capabilities a
//! source may add, and the connections it hands back.
//!
//! Each source crate (`crates/integrations/sources/source_*`) implements
//! [`Source`], and `integration_catalog` registers them in a [`SourceSet`],
//! which [`Connectors`](crate::service::Connectors) runs over. Nothing in
//! this crate matches on a source: what differs between sources is data
//! they declare ([`SourceInfo`]), the rows of the catalog, or a refusal.

pub use crate::served::Actor;

use crate::models::{
    AddedBy, ApiBytesResponse, ApiRequest, ApiResponse, ConnectRedirect, ConnectStep,
    ConnectingFor, ConnectorId, ConnectorKey, ServerAuth, ServerUrl, StaticServerAuth, Upstream,
    VendorRevocation,
};
use crate::ports::GrantState;
use crate::served::{ConnectionRef, Served, ServedResult};
use crate::serving::{EndpointName, Icon, SourceApp, SourceAppId};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A user, as the sources are given one.
pub type UserId = MacroUserIdStr<'static>;

/// A source's id: a `sources.id` value. Opaque: each source crate declares
/// its own as a constant, and nothing matches on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId(&'static str);

impl SourceId {
    /// The id `id`, as a source crate declares it (`pub const ID`).
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    /// The id as `sources.id` stores it.
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl std::fmt::Display for SourceId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

/// What users are told provides a connection. Declared by the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Provider {
    /// The stable value clients receive for it (`"macro"`, `"custom"`, a
    /// third party's own); sources Macro runs share one. Clients reject a
    /// value they don't know, so a new one is a wire change.
    pub key: &'static str,
    /// The name shown for it.
    pub name: &'static str,
    /// Whether a third party, not Macro, holds the vendor's grant.
    pub third_party: bool,
}

/// What an API connection through a source can do, for offering an app
/// nobody has connected yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApiTraits {
    /// Whether a connection names the vendor account it signs in as.
    pub names_account: bool,
    /// Whether a connection can carry a raw response body (file downloads).
    pub downloads: bool,
}

/// What a source declares about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceInfo {
    /// Its id.
    pub id: SourceId,
    /// What users are told provides its connections.
    pub provider: Provider,
    /// What its API connections can do.
    pub api: ApiTraits,
}

/// What a new connection is for, as the source knows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectTarget<'a> {
    /// One of the source's apps, by the source's id.
    App(&'a SourceAppId),
    /// A server at an address.
    Server(&'a ServerUrl),
}

/// A request to start connecting.
#[derive(Clone, Copy, Debug)]
pub struct ConnectRequest<'a> {
    /// The signed-in user starting it.
    pub user: &'a UserId,
    /// What to connect.
    pub target: ConnectTarget<'a>,
    /// Who the connection is for. A source that can connect only the
    /// signed-in person refuses a managed account with
    /// [`SourceRefusal::SignedInAccountOnly`](crate::ports::SourceRefusal).
    pub connecting: ConnectingFor,
}

/// How a connect flow ends.
#[derive(Clone, Copy, Debug)]
pub enum Finish<'a> {
    /// An OAuth-style redirect came back. `may_finish` is the accounts the
    /// caller may finish a flow for (the signed-in user and every account
    /// they manage) on an authenticated route, `None` on the public callback
    /// route. Where it is given, a source checks its flow's own user is in
    /// it before redeeming anything, and answers `Ok(None)` without
    /// consuming the flow when not.
    Redirect {
        /// What the redirect carried.
        redirect: &'a ConnectRedirect,
        /// Whom the caller may finish a flow for, where the route knows.
        may_finish: Option<&'a [UserId]>,
    },
    /// The user came back from a hosted dialog for `app`; the catalog asks
    /// only the source the integration is placed at.
    Returned {
        /// The user who came back.
        user: &'a UserId,
        /// The app the dialog was for.
        app: &'a SourceAppId,
    },
}

/// A finished connect flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// Whose connection it is.
    pub user: UserId,
    /// The source's own handle for it.
    pub key: ConnectorKey,
}

/// A change to a connection the user holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionChange {
    /// Turn it on or off.
    Enabled(bool),
    /// Rename it.
    Name(String),
    /// Set or clear static API-key authentication on a custom server.
    StaticAuth(Option<StaticServerAuth>),
}

/// How hard a removal tries at the vendor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveMode {
    /// Remove here; revoke at the vendor where possible; report what
    /// happened.
    BestEffort,
    /// Account closure: a revocation that fails keeps the connection and
    /// fails.
    MustRevoke,
}

/// What a removal did at the vendor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removal {
    /// The vendor-side revocation, where the source has one.
    pub revocation: Option<VendorRevocation>,
}

/// A source of connections: where a connection's grant lives and how it is
/// reached. Generic over the MCP session type, so this crate never names
/// rmcp.
#[async_trait::async_trait]
pub trait Source<S: Send + Sync + 'static>: Send + Sync {
    /// What the source declares about itself.
    fn info(&self) -> SourceInfo;

    /// The source's own catalog (ids, endpoints, display data), through a
    /// short cache. It validates catalog rows; it never decides serving.
    async fn apps(&self) -> Result<Vec<SourceApp>, Report>;

    /// Every connection the source holds for `user`.
    async fn connections(&self, user: &UserId) -> Result<Vec<SourceConnection<S>>, Report>;

    /// Start connecting.
    async fn connect(&self, request: ConnectRequest<'_>) -> Result<ConnectStep, Report>;

    /// Finish a connect flow. `Ok(None)`: not a flow this source started.
    async fn finish(&self, finish: Finish<'_>) -> Result<Option<Finished>, Report>;

    /// Change a connection `user` holds here, by the source's handle.
    async fn update(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        change: &ConnectionChange,
    ) -> Result<(), Report>;

    /// Remove a connection `user` holds here, by the source's handle.
    async fn remove(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        mode: RemoveMode,
    ) -> Result<Removal, Report>;
}

/// One connection a source holds for a user, with what it provides.
pub struct SourceConnection<S> {
    /// A stable opaque reference: the audit record's connection, ties and
    /// de-duplication.
    pub id: ConnectionRef,
    /// The source's own handle, given back to [`Source::update`] and
    /// [`Source::remove`]: the app it is stored under, or a server's URL.
    pub key: ConnectorKey,
    /// The source apps it connects, by the source's ids; none for a server
    /// added by URL.
    pub apps: Vec<SourceAppId>,
    /// The integration its store records it under, where the source reads
    /// one: what it counts for, needing to be made again, when no catalog
    /// row backs any of its source apps (a deprecated source's connection
    /// to a legacy product, whose rows are gone).
    pub integration: Option<ConnectorId>,
    /// The display name.
    pub name: String,
    /// Its own icon, for a connection that is to no app: a server added by
    /// URL always has one (its MCP `serverInfo` icon, its site's favicon or
    /// a monogram). `None` for a connection to apps, which shows its apps'.
    pub icon: Option<Icon>,
    /// Whether the user has it turned on.
    pub enabled: bool,
    /// What it holds to sign in with.
    pub grant: GrantState,
    /// Non-secret authentication metadata for a server added by URL (`None`
    /// for catalog apps).
    pub auth: Option<ServerAuth>,
    /// MCP access, where the source provides it.
    pub mcp: Option<Arc<dyn McpConnection<S>>>,
    /// API access, where the source provides it.
    pub api: Option<Arc<dyn ApiConnection>>,
}

// Clone written out: a derive would require `S: Clone`; only the `Arc`s are cloned.
impl<S> Clone for SourceConnection<S> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            key: self.key.clone(),
            apps: self.apps.clone(),
            integration: self.integration.clone(),
            name: self.name.clone(),
            icon: self.icon.clone(),
            enabled: self.enabled,
            grant: self.grant,
            auth: self.auth.clone(),
            mcp: self.mcp.clone(),
            api: self.api.clone(),
        }
    }
}

impl<S> std::fmt::Debug for SourceConnection<S> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SourceConnection")
            .field("id", &self.id)
            .field("key", &self.key)
            .field("apps", &self.apps)
            .field("enabled", &self.enabled)
            .field("grant", &self.grant)
            .field("auth", &self.auth)
            .field("mcp", &self.mcp.is_some())
            .field("api", &self.api.is_some())
            .finish_non_exhaustive()
    }
}

/// One MCP session a connection serves.
pub struct Dialed<S> {
    /// The server it is, when the connection serves several; `None` for
    /// the only one.
    pub server: Option<EndpointName>,
    /// The session, with who serves it.
    pub session: Served<S>,
}

/// A connection that serves MCP.
#[async_trait::async_trait]
pub trait McpConnection<S>: Send + Sync {
    /// Every session the connection serves: one unnamed, or one per named
    /// server. A grant that no longer works fails with
    /// [`SourceRefusal::NeedsReauth`](crate::ports::SourceRefusal).
    async fn dial(&self) -> Result<Vec<Dialed<S>>, Report>;

    /// The address and credential for the egress proxy, refreshed if about
    /// to expire; [`Upstream`] says who serves it.
    async fn upstream(&self) -> Result<Upstream, Report>;
}

/// What an API connection says about itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApiConnectionTraits<'a> {
    /// The vendor credential's opaque identity, where the source exposes
    /// one (for `ApiHandle::uses_same_credential`).
    pub identity: Option<&'a str>,
    /// Whether [`ApiConnection::call_bytes`] can carry a raw body.
    pub downloads: bool,
}

/// A connection that can call its app's REST API.
#[async_trait::async_trait]
pub trait ApiConnection: Send + Sync {
    /// What the connection says about itself.
    fn traits(&self) -> ApiConnectionTraits<'_>;

    /// Send `request` with the connection's credentials. A non-2xx answer
    /// is a response, not an error; either way it says who served it.
    async fn call(&self, request: ApiRequest) -> ServedResult<ApiResponse>;

    /// Send `request` and keep the body byte for byte, reading no more than
    /// `limit` bytes of it. A source that cannot carry raw bodies refuses.
    async fn call_bytes(&self, request: ApiRequest, limit: u64) -> ServedResult<ApiBytesResponse>;
}

/// Capability: every user with an enabled connection to any of `apps`, read
/// from Macro's own rows, never the vendor (background sync candidates).
#[async_trait::async_trait]
pub trait Holders: Send + Sync {
    /// The users holding an enabled connection to any of `apps`.
    async fn holders(&self, apps: &[SourceAppId]) -> Result<Vec<UserId>, Report>;
}

/// Capability: address a user who has no connection to `app` (tools list;
/// calls fail until they connect).
#[async_trait::async_trait]
pub trait AddressUnconnected: Send + Sync {
    /// Where `user` would reach `app`, if the source can say.
    async fn address(&self, user: &UserId, app: &SourceAppId) -> Result<Option<Upstream>, Report>;
}

/// Capability: keeps servers users add by URL. At most one per process.
#[async_trait::async_trait]
pub trait ServerDirectory<S: Send + Sync + 'static>: Send + Sync {
    /// Add the server at `url` for `user`, named `name`, optionally configured
    /// with static API-key authentication.
    async fn add_server(
        &self,
        user: &UserId,
        url: &ServerUrl,
        name: &str,
        added_by: AddedBy,
        static_auth: Option<StaticServerAuth>,
    ) -> Result<SourceConnection<S>, Report>;
}

/// One source of a process, with the capabilities it registered.
pub struct Registered<S> {
    source: Arc<dyn Source<S>>,
    holders: Option<Arc<dyn Holders>>,
    unconnected: Option<Arc<dyn AddressUnconnected>>,
    servers: Option<Arc<dyn ServerDirectory<S>>>,
}

// Clone written out: a derive would require `S: Clone`; only the `Arc`s are cloned.
impl<S> Clone for Registered<S> {
    fn clone(&self) -> Self {
        Self {
            source: Arc::clone(&self.source),
            holders: self.holders.clone(),
            unconnected: self.unconnected.clone(),
            servers: self.servers.clone(),
        }
    }
}

impl<S: Send + Sync + 'static> Registered<S> {
    /// `source`, with no capabilities.
    pub fn new(source: Arc<dyn Source<S>>) -> Self {
        Self {
            source,
            holders: None,
            unconnected: None,
            servers: None,
        }
    }

    /// With background sync candidates.
    pub fn holders(mut self, holders: Arc<dyn Holders>) -> Self {
        self.holders = Some(holders);
        self
    }

    /// With addressing unconnected users.
    pub fn unconnected(mut self, address: Arc<dyn AddressUnconnected>) -> Self {
        self.unconnected = Some(address);
        self
    }

    /// As the process's directory of servers added by URL.
    pub fn servers(mut self, directory: Arc<dyn ServerDirectory<S>>) -> Self {
        self.servers = Some(directory);
        self
    }

    /// The source.
    pub fn source(&self) -> &Arc<dyn Source<S>> {
        &self.source
    }

    /// Its background sync candidates, if registered.
    pub fn holders_capability(&self) -> Option<&Arc<dyn Holders>> {
        self.holders.as_ref()
    }

    /// Its addressing of unconnected users, if registered.
    pub fn unconnected_capability(&self) -> Option<&Arc<dyn AddressUnconnected>> {
        self.unconnected.as_ref()
    }

    /// Its server directory, if registered.
    pub fn servers_capability(&self) -> Option<&Arc<dyn ServerDirectory<S>>> {
        self.servers.as_ref()
    }
}

/// Why a set of sources could not be composed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CompositionError {
    /// Two sources declared one id.
    #[error("two sources declare the id `{0}`")]
    DuplicateSource(SourceId),
    /// Two sources registered a server directory.
    #[error("sources `{0}` and `{1}` both keep servers added by URL")]
    TwoServerDirectories(SourceId, SourceId),
}

/// Every source of a process with its capabilities, by id. Built once by
/// `integration_catalog`.
pub struct SourceSet<S> {
    entries: BTreeMap<SourceId, Registered<S>>,
    servers: Option<SourceId>,
}

// Clone written out, as for `Registered`: the services and the catalog's
// admin share one set of sources.
impl<S> Clone for SourceSet<S> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            servers: self.servers,
        }
    }
}

impl<S: Send + Sync + 'static> SourceSet<S> {
    /// The set of `entries`. Refuses two sources with one id and two server
    /// directories.
    pub fn new(entries: Vec<Registered<S>>) -> Result<Self, CompositionError> {
        let mut set = BTreeMap::new();
        let mut servers: Option<SourceId> = None;
        for entry in entries {
            let id = entry.source.info().id;
            if entry.servers.is_some() {
                if let Some(other) = servers {
                    return Err(CompositionError::TwoServerDirectories(other, id));
                }
                servers = Some(id);
            }
            if set.insert(id, entry).is_some() {
                return Err(CompositionError::DuplicateSource(id));
            }
        }
        Ok(Self {
            entries: set,
            servers,
        })
    }

    /// The source registered as `id`.
    pub fn get(&self, id: SourceId) -> Option<&Registered<S>> {
        self.entries.get(&id)
    }

    /// Every registered source, by id.
    pub fn iter(&self) -> impl Iterator<Item = &Registered<S>> {
        self.entries.values()
    }

    /// The source keeping servers added by URL, if one registered.
    pub fn server_directory(&self) -> Option<&Registered<S>> {
        self.servers.and_then(|id| self.entries.get(&id))
    }

    /// The source whose `sources.id` is `id`; `None` for an id no
    /// registered source declares.
    pub fn parse(&self, id: &str) -> Option<SourceId> {
        self.entries
            .keys()
            .copied()
            .find(|known| known.as_str() == id)
    }
}
