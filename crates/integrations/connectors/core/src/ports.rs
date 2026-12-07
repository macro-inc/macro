//! What the domain needs from each source, from the flag and from the
//! overlay table. Only the `connectors_*` crates implement or name these.
//!
//! `Source`, `McpConnection` and `ApiConnection` use `#[async_trait]`
//! because they must be object-safe: one user's answer holds connections
//! from several sources side by side (`Arc<dyn McpConnection<Server>>`), and
//! the service walks every source in one list (`Arc<dyn Source<Server>>`).

use crate::catalog::Overlays;
use crate::models::{
    AddedBy, ApiBytesResponse, ApiRequest, ApiResponse, Completed, ConnectCompletion, ConnectStep,
    ConnectSurface, ConnectingFor, ConnectorId, ConnectorKey, Revocation, ServerUrl, Surfaces,
    Upstream,
};
use crate::tokens::CallContext;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;

/// Which source holds a connection. Only the resolver reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    /// Servers dialed directly with Macro's own OAuth client (`mcp_servers`).
    Native,
    /// GitHub, authorized by the user's Macro account link.
    GithubLink,
    /// Macro's connector service, counted for the apps its catalog lists
    /// while the `connector-service` rollout is on for the user.
    ConnectorService,
}

impl SourceKind {
    /// Whether only the account signed in to the browser can connect through
    /// this source: the GitHub link page links whoever is signed in, so it
    /// can't connect a managed account.
    pub(crate) fn signed_in_account_only(self) -> bool {
        match self {
            Self::GithubLink => true,
            Self::Native | Self::ConnectorService => false,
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
    /// The vendor account it is signed in to, as the vendor labels it (an
    /// email or workspace), when the source knows it.
    pub account_label: Option<String>,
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
            account_label: self.account_label.clone(),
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
    /// The connection's grant lacks scopes the call needs: only the user
    /// authorizing again, granting them, mends it.
    #[error("the connection to {key} lacks the scopes {needed:?}")]
    MissingScope {
        /// The connection.
        key: ConnectorKey,
        /// The scopes the call needs, as the vendor names them.
        needed: Vec<String>,
    },
    /// The vendor, or the service holding the connection, is unavailable
    /// for now: the same call may work later.
    #[error("the connection to {0} is unavailable for now")]
    Unavailable(ConnectorKey),
    /// The source does not serve this key at all.
    #[error("this source does not serve {0}")]
    Unsupported(ConnectorKey),
    /// An agent tried to add a server that is not public `https`.
    #[error("`{0}` is not a public https URL")]
    NonPublic(ServerUrl),
    /// A server's display name is empty.
    #[error("the name is empty")]
    EmptyName,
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

    /// Every user with an enabled connection to `app` here: the candidates a
    /// background sync resolves one by one.
    async fn holders(
        &self,
        app: &ConnectorId,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>;

    /// Begin connecting `key` for the user: an app, or signing in to a
    /// server added by URL. `connecting` says whether the user is the
    /// signed-in account or one it manages, which a hosted flow's way back
    /// to the web app names. `surface` asks for the provider serving one of
    /// the app's surfaces where two serve it; `None` connects the app's
    /// default.
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        connecting: ConnectingFor,
        surface: Option<ConnectSurface>,
    ) -> Result<ConnectStep, rootcause::Report>;

    /// Record the connection the user just finished making to `app`.
    /// `completion` is what the browser brought back from a hosted flow:
    /// a source whose flows end that way refuses to record without it.
    /// Announces the connection only when this call made it known.
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        completion: Option<&ConnectCompletion>,
    ) -> Result<Completed<SourceConnection<Server>>, rootcause::Report>;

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
    /// can (removing GitHub unlinks the account), and say what became of
    /// its grant at the app.
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Revocation, rootcause::Report>;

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

    /// The address and credential the egress proxy stamps onto a sandbox's
    /// request, refreshed if it was about to expire, for a call made in
    /// `context` (a source minting per call carries it in the credential).
    /// A grant that no longer works fails with [`SourceRefusal::NeedsReauth`].
    async fn upstream(&self, context: &CallContext) -> Result<Upstream, rootcause::Report>;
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

/// The connector service's rollout flag for a user. Read in one place only, through one
/// cache; the resolver counts a failed read as off (rule 9).
pub trait ConnectorServiceFlagReader: Send + Sync + 'static {
    /// Whether the flag is on for `user`.
    fn read(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;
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
