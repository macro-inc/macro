//! What the domain needs from each source, from the ConnectV2 flag and from
//! the overlay table. Only the `connectors_*` crates implement or name these.
//!
//! `Source`, `McpConnection` and `ApiConnection` use `#[async_trait]`
//! because they must be object-safe: one user's answer holds connections
//! from four different sources side by side (`Arc<dyn McpConnection<Server>>`), and
//! the service walks every source in one list (`Arc<dyn Source<Server>>`).

use crate::catalog::{HostedApps, Overlays};
use crate::models::{
    AddedBy, ApiBytesResponse, ApiRequest, ApiResponse, ConnectRedirect, ConnectStep, ConnectorId,
    ConnectorKey, Provider, ServerUrl, Surfaces, Upstream, VendorRevocation,
};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;

/// Which source holds a connection. Only the resolver reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    /// Servers dialed directly with Macro's own OAuth client (`mcp_servers`).
    Native,
    /// GitHub, authorized by the user's Macro account link.
    GithubLink,
    /// Pipedream Connect (`pipedream_mcp_connections`, provider `pipedream`).
    Pipedream,
    /// The connector service (ConnectV2), with Macro as its OAuth client
    /// (`connector_connections`, `connector_grants`).
    ConnectV2,
    /// Nango Cloud (`nango_connections`), through Nango-managed OAuth apps.
    Nango,
    /// Composio (`composio_connections`), through Composio-managed auth
    /// configs.
    Composio,
}

impl SourceKind {
    /// Who a connection through this source to an app is served by. A
    /// native row that is an app is Macro's built-in directory (the vendor's
    /// server at its overlay address, signed in to with Macro's own OAuth
    /// client), so it is Macro's. A native row that is a server is the
    /// resolver's to name (`resolve::provider`).
    pub(crate) fn app_provider(self) -> Provider {
        match self {
            Self::Native => Provider::Macro,
            Self::GithubLink => Provider::Macro,
            Self::Pipedream => Provider::Pipedream,
            Self::ConnectV2 => Provider::Macro,
            Self::Nango => Provider::Nango,
            Self::Composio => Provider::Composio,
        }
    }

    /// Whether only the account signed in to the browser can connect through
    /// this source: the GitHub link page links whoever is signed in, so it
    /// can't connect a managed account.
    pub(crate) fn signed_in_account_only(self) -> bool {
        match self {
            Self::GithubLink => true,
            Self::Native | Self::Pipedream | Self::ConnectV2 | Self::Nango | Self::Composio => {
                false
            }
        }
    }
}

/// One connection a source holds for a user, with what it provides.
pub struct SourceConnection<Server> {
    /// The source holding it.
    pub source: SourceKind,
    /// The app it is to, or for a native row always the server's URL: the
    /// resolver decides whether that URL is an app (rule 5).
    pub key: ConnectorKey,
    /// The source's own identifier for it (the stored app slug, the URL as
    /// typed). Breaks ties between two connections to one app, so the answer
    /// never depends on row order.
    pub source_id: String,
    /// The display name.
    pub name: String,
    /// Whether the user has it turned on.
    pub enabled: bool,
    /// What it holds to sign in with.
    pub grant: GrantState,
    /// MCP access, when the source provides it for this app.
    pub mcp: Option<Arc<dyn McpConnection<Server>>>,
    /// API access, when the source provides it for this app.
    pub api: Option<Arc<dyn ApiConnection>>,
}

// Clone written out: a derive would require `Server: Clone`, and only the `Arc`s are cloned.
impl<Server> Clone for SourceConnection<Server> {
    fn clone(&self) -> Self {
        Self {
            source: self.source,
            key: self.key.clone(),
            source_id: self.source_id.clone(),
            name: self.name.clone(),
            enabled: self.enabled,
            grant: self.grant,
            mcp: self.mcp.clone(),
            api: self.api.clone(),
        }
    }
}

impl<Server> std::fmt::Debug for SourceConnection<Server> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SourceConnection")
            .field("source", &self.source)
            .field("key", &self.key)
            .field("source_id", &self.source_id)
            .field("enabled", &self.enabled)
            .field("grant", &self.grant)
            .field("mcp", &self.mcp.is_some())
            .field("api", &self.api.is_some())
            .finish_non_exhaustive()
    }
}

/// What a connection holds to sign in with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantState {
    /// A grant that works, as far as the source can tell without asking the
    /// vendor.
    Working,
    /// A grant that works, but a call through it was refused for a scope it
    /// lacks: still usable, and connecting again steps it up (merges the
    /// scopes into the same grant).
    NeedsScope,
    /// No grant at all: a server added by URL and never signed in to. Such a
    /// server may take anonymous requests; an app never does.
    Missing,
    /// A grant known not to work (a GitHub link whose token GitHub refuses,
    /// a native sign-in that never finished, an expired token with nothing
    /// to refresh it): only the user authorizing again mends it.
    Dead,
}

/// Why a source refused an operation, carried as the context of the
/// operation's report so the service answers with the matching
/// [`ConnectorsError`](crate::models::ConnectorsError) rather than an
/// internal error.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SourceRefusal {
    /// The source holds no connection to this key for the user.
    #[error("the source holds no connection to {0}")]
    NotFound(ConnectorKey),
    /// The connection's grant no longer works; only the user authorizing
    /// again mends it.
    #[error("the connection to {0} must be authorized again")]
    NeedsReauth(ConnectorKey),
    /// The source does not serve this key at all.
    #[error("this source does not serve {0}")]
    Unsupported(ConnectorKey),
    /// An agent tried to add a server that is not public `https`.
    #[error("`{0}` is not a public https URL")]
    NonPublic(ServerUrl),
    /// A server's display name is empty.
    #[error("the name is empty")]
    EmptyName,
    /// The grant lacks a scope the call needs: connecting again steps it up
    /// (the grant keeps working for everything else).
    #[error("{0} needs more access: connect it again to grant it")]
    NeedsScope(ConnectorKey),
    /// A connect redirect names no flow this source started for the user.
    #[error("no such connect flow")]
    UnknownConnect,
    /// The authorization server refused the connect, or its redirect does
    /// not check out.
    #[error("the connect was refused: {0}")]
    RefusedConnect(String),
    /// The authorization server refused how Macro asked it to connect (its
    /// client or request settings); the cause is the report's child.
    #[error("the authorization server refused Macro's connect request")]
    Misconfigured,
}

/// One place a user's connections live.
#[async_trait::async_trait]
pub trait Source<Server: Send + Sync + 'static>: Send + Sync {
    /// Which source this is.
    fn kind(&self) -> SourceKind;

    /// The user's connections held by this source, each with what it
    /// provides, enabled or not.
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<SourceConnection<Server>>, rootcause::Report>;

    /// Whether this source serves an app, and with which surfaces.
    async fn supports(&self, app: &ConnectorId) -> Result<Option<Surfaces>, rootcause::Report>;

    /// The app of this source's that `app` is one product of, when `app`
    /// is not one of its apps itself (rule 10): the connector serves Google
    /// Drive as its `google` provider's `drive` server. `None` for every
    /// source but the connector.
    async fn provider_of(
        &self,
        _app: &ConnectorId,
    ) -> Result<Option<ConnectorId>, rootcause::Report> {
        Ok(None)
    }

    /// Every user with an enabled connection to `app` here: the candidates a
    /// background sync resolves one by one.
    async fn holders(
        &self,
        app: &ConnectorId,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>;

    /// How to reach `app` for a user who holds no usable connection to it
    /// here, when this source can address them anyway: one that scopes a
    /// call by user and app, so listing the app's tools works and calling
    /// one fails until they connect. `None` for a source that needs the
    /// user's own connection to reach the app at all.
    async fn address_unconnected(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Option<Upstream>, rootcause::Report> {
        Ok(None)
    }

    /// Begin connecting `key` for the user: an app, or signing in to a
    /// server added by URL.
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<ConnectStep, rootcause::Report>;

    /// The account a connect flow this source started is for, read from
    /// the `state` its redirect brings back; `None` for a flow it did not
    /// start. Nothing is consumed.
    async fn redirect_account(
        &self,
        _state: &str,
    ) -> Result<Option<MacroUserIdStr<'static>>, rootcause::Report> {
        Ok(None)
    }

    /// Finish the connect flow `redirect` ends, for `user` (the account
    /// [`redirect_account`](Self::redirect_account) named): redeem the code
    /// and record the connection. Answers the app it connected. Refuses
    /// with [`SourceRefusal::UnknownConnect`] a flow it did not start for
    /// `user`.
    async fn finish_redirect(
        &self,
        _user: &MacroUserIdStr<'static>,
        _redirect: &ConnectRedirect,
    ) -> Result<ConnectorId, rootcause::Report> {
        Err(rootcause::Report::new(SourceRefusal::UnknownConnect).into_dynamic())
    }

    /// Record the connection the user just finished making to `app`.
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<SourceConnection<Server>, rootcause::Report>;

    /// Turn the user's connection to `key` on or off.
    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> Result<(), rootcause::Report>;

    /// Rename the user's connection to `key`.
    async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        name: &str,
    ) -> Result<(), rootcause::Report>;

    /// Remove the user's connection to `key`, revoking it where the source
    /// can (removing GitHub unlinks the account).
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), rootcause::Report>;

    /// [`remove`](Self::remove), answering what happened at the vendor where
    /// this source can tell (`None` where it can't).
    async fn remove_reporting(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Option<VendorRevocation>, rootcause::Report> {
        self.remove(user, key).await.map(|()| None)
    }

    /// Remove the connection as [`remove`](Self::remove) does, for closing
    /// the account: where this source revokes with a provider, a revocation
    /// that fails keeps the connection and fails, so a repeat can revoke it.
    async fn close(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), rootcause::Report>;
}

/// What a caller may ask of the tools an [`McpRuntime`] builds besides
/// calling them as a tool set, so a domain core can bound them without naming
/// the MCP client.
pub trait UserToolset: Send + Sync + 'static {
    /// Whether the dialed sessions listed no tools.
    fn is_empty(&self) -> bool;
}

/// The live MCP session a dial opens, and the toolset built over a user's
/// dialed sessions. The core only passes sessions through; the outbound
/// runtime builds the tools, so no core type names the MCP client.
pub trait McpRuntime: Send + Sync + 'static {
    /// The live session one dial opens.
    type Server: Send + Sync + 'static;
    /// The tools built over a user's dialed sessions.
    type Tools: Send;

    /// Build one toolset over the sessions dialed for a user.
    fn assemble(
        servers: Vec<DialedServer<Self::Server>>,
    ) -> impl Future<Output = Self::Tools> + Send;
}

/// One session dialed for a user, with the name its tools are listed under.
pub struct DialedServer<Server> {
    /// The display name of the connection, the server segment of every tool name.
    pub name: String,
    /// The open session.
    pub client: Server,
}

/// A connection that serves MCP.
#[async_trait::async_trait]
pub trait McpConnection<Server>: Send + Sync {
    /// Open an MCP session in process, for chat and in-process agents.
    /// Credentials refreshed while connecting are persisted by the source.
    /// A grant that no longer works fails with [`SourceRefusal::NeedsReauth`].
    async fn dial(&self) -> Result<Server, rootcause::Report>;

    /// Every MCP session the connection serves, each named by its server
    /// when there are several (a connector provider whose client covers
    /// several MCP servers); a connection with one server is [`dial`](Self::dial).
    async fn dial_servers(&self) -> Result<Vec<(Option<String>, Server)>, rootcause::Report>
    where
        Server: Send,
    {
        Ok(vec![(None, self.dial().await?)])
    }

    /// The address and credential the egress proxy stamps onto a sandbox's
    /// request, refreshed if it was about to expire. A grant that no longer
    /// works fails with [`SourceRefusal::NeedsReauth`].
    async fn upstream(&self) -> Result<Upstream, rootcause::Report>;
}

/// A connection that can call its app's REST API.
#[async_trait::async_trait]
pub trait ApiConnection: Send + Sync {
    /// Opaque vendor credential identity when the source exposes one.
    fn credential_identity(&self) -> Option<&str> {
        None
    }

    /// Whether [`call_bytes`](Self::call_bytes) can carry a raw body. A
    /// source that cannot keeps the default refusal.
    fn downloads_bytes(&self) -> bool {
        false
    }

    /// Send `request` with the connection's credentials. A non-2xx answer is
    /// a response, not an error.
    async fn call(&self, request: ApiRequest) -> Result<ApiResponse, rootcause::Report>;

    /// Send `request` and keep the answer's body byte for byte, for file
    /// downloads, reading no more than `limit` bytes of it (a longer body is
    /// [`ApiBytesResponse::over_limit`]). Sources that cannot carry raw
    /// bodies refuse.
    async fn call_bytes(
        &self,
        _request: ApiRequest,
        _limit: u64,
    ) -> Result<ApiBytesResponse, rootcause::Report> {
        Err(rootcause::report!(
            "this connection cannot download file contents"
        ))
    }
}

/// A user's rollout flags, as one read answers them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RolloutFlags {
    /// `connect-v2`: the user's apps come from the connector service.
    pub connect_v2: bool,
    /// `nango`: Nango Cloud serves its integrations' apps to the user. It
    /// counts only beside `connect-v2`.
    pub nango: bool,
    /// `composio`: Composio serves its auth configs' apps to the user. It
    /// counts only beside `connect-v2`.
    pub composio: bool,
}

/// The rollout flags (`connect-v2`, `nango`, `composio`) for a user. Read in one place
/// only, through one cache; the resolver counts a failed read as both off.
pub trait RolloutFlagReader: Send + Sync + 'static {
    /// The flags for `user`.
    fn read(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<RolloutFlags, rootcause::Report>> + Send;
}

/// The apps a hosted source (Nango, Composio) serves, read from the source
/// itself through a short cache. Never fails: an outage is no apps, logged
/// by the adapter.
pub trait HostedAppsReader: Send + Sync + 'static {
    /// The apps the source serves now.
    fn read(&self) -> impl Future<Output = HostedApps> + Send;
}

/// A fixed set of apps, for tests and processes without the source.
impl HostedAppsReader for HostedApps {
    async fn read(&self) -> HostedApps {
        self.clone()
    }
}

/// The `mcp_overlays` table: catalog apps served by the vendor's own MCP
/// server through the native source.
pub trait OverlayCatalog: Send + Sync + 'static {
    /// Every overlaid app with its server.
    fn overlays(&self) -> impl Future<Output = Result<Overlays, rootcause::Report>> + Send;
}

/// Adding servers by URL. Only the native source holds them.
///
/// Object-safe (`#[async_trait]`): the service holds it as
/// `Arc<dyn ServerDirectory>` so its type names no adapter.
#[async_trait::async_trait]
pub trait ServerDirectory<Server: Send + Sync + 'static>: Send + Sync {
    /// Add `url` for the user, enabled and not yet signed in to, or return
    /// the row the user already has there. An agent may add only public
    /// `https` destinations; refusing one answers
    /// [`SourceRefusal::NonPublic`], and an empty name
    /// [`SourceRefusal::EmptyName`].
    async fn add_server(
        &self,
        user: &MacroUserIdStr<'static>,
        url: &ServerUrl,
        name: &str,
        added_by: AddedBy,
    ) -> Result<SourceConnection<Server>, rootcause::Report>;
}
