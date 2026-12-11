//! What the domain needs besides the sources ([`crate::source`]): the MCP
//! runtime that turns dialed sessions into tools, how a source refuses an
//! operation, and the catalog tables' store and writer. Only the source
//! crates and `integration_catalog` implement these.

use crate::models::{ConnectorKey, InvalidServerAuth, ServerUrl};
use crate::served::{CallScope, ServedBy};
use std::sync::Arc;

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
    /// A grant known not to work (an account link whose token the vendor
    /// refuses, a sign-in that never finished, an expired token with nothing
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
    /// Only the account signed in to the browser can make this connection
    /// (an account link page links whoever is signed in), so it can't be
    /// made for a managed account.
    #[error("only the signed-in account can make this connection")]
    SignedInAccountOnly,
    /// Static API-key authentication is invalid or not allowed for this target.
    #[error(transparent)]
    InvalidServerAuth(#[from] InvalidServerAuth),
    /// The server does not advertise OAuth discovery or dynamic client
    /// registration (for example, it requires a static API key).
    #[error("this server does not support OAuth sign-in; configure an API key instead")]
    OAuthNotSupported,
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

    /// Build one toolset over the sessions dialed for a user, recording
    /// each tool call through it to `audit`, once.
    fn assemble(
        servers: Vec<DialedServer<Self::Server>>,
        audit: Arc<dyn crate::served::AuditSink>,
    ) -> impl Future<Output = Self::Tools> + Send;
}

/// One session dialed for a user, with the name its tools are listed under.
pub struct DialedServer<Server> {
    /// The display name of the connection, the server segment of every tool name.
    pub name: String,
    /// The open session.
    pub client: Server,
    /// Who the session's tool calls are for and what they reach.
    pub scope: CallScope,
    /// Who serves the session.
    pub by: ServedBy,
}

/// The catalog tables (`sources`, `integration_sources`,
/// `integration_apps`), read through a short cache.
/// A failed read fails the caller: the catalog is never guessed.
pub trait CatalogStore: Send + Sync + 'static {
    /// The tables as they stand.
    fn read(
        &self,
    ) -> impl Future<Output = Result<Arc<crate::serving::CatalogTable>, rootcause::Report>> + Send;
}

/// A fixed catalog, for tests and processes without the database.
impl CatalogStore for Arc<crate::serving::CatalogTable> {
    async fn read(&self) -> Result<Arc<crate::serving::CatalogTable>, rootcause::Report> {
        Ok(Arc::clone(self))
    }
}

/// One change to the catalog, written with its history in one
/// transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogChange {
    /// Set a source's status and copy.
    SourceStatus {
        /// The source.
        source: crate::source::SourceId,
        /// Its new status.
        status: crate::serving::ServingStatus,
        /// What users are told.
        user_copy: Option<String>,
    },
    /// Insert or replace rows, all at once: moving an integration is its old
    /// row going deprecating and its new row coming in healthy, in that
    /// order (the one-serving-row index refuses the other).
    Rows {
        /// The rows, in order.
        rows: Vec<crate::serving::IntegrationRow>,
        /// What users call each integration the rows name that the catalog
        /// names nowhere yet (never a product): connections reference
        /// `integration_apps`, so an integration without a row there can't
        /// be connected. Inserted first, never replacing a row.
        new_apps: Vec<crate::serving::IntegrationApp>,
    },
    /// Insert or replace what users call an integration.
    App(crate::serving::IntegrationApp),
}

/// The tables changed between a change's checks and its write: another
/// change got in first. The writer's error carries it as its context; the
/// change was not written, and checking it again against the new tables is
/// safe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the catalog changed while this change was checked")]
pub struct CatalogChanged;

/// The one write path to the catalog tables. Only the catalog admin
/// service calls it, after its checks; hand-edited SQL is a bug.
#[async_trait::async_trait]
pub trait CatalogWriter: Send + Sync {
    /// Apply `change`, recording who made it and why, with the rows' and
    /// sources' history, in one transaction. Writes are serialized; when
    /// `checked` is given (the tables the change was checked against), the
    /// write is refused with [`CatalogChanged`] if the tables no longer
    /// equal it once the writer holds the catalog's lock.
    async fn write(
        &self,
        change: CatalogChange,
        checked: Option<&crate::serving::CatalogTable>,
        set_by: &str,
        reason: &str,
    ) -> Result<(), rootcause::Report>;
}
