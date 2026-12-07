//! The data the ports exchange. Plain types; no behaviour beyond small helpers.

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use url::Url;

// ---------- Identifiers ----------

/// A user in Macro's auth system: Macro's shared user ID type. Every connection
/// belongs to one; every call acts for one. Over HTTP it comes only from a
/// verified Macro user token.
pub type MacroUserId = macro_user_id::user_id::MacroUserIdStr<'static>;

/// A provider in the catalog, e.g. "notion". MCP servers named by URL use `ConnectTarget`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProviderId(pub String);

/// One connected account. Opaque, made by the service.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConnectionId(pub String);

/// One connect flow. Single use, expires in minutes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(pub String);

/// An OAuth scope as the provider spells it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Scope(pub String);

/// The account's ID at the provider.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub String);

/// An OAuth client ID at a vendor or authorization server.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClientId(pub String);

// ---------- Secrets and credentials ----------

/// A secret value. `Debug` never prints it. Never serialized to callers.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// A user's credential for one connection, by shape. Sealed at rest; open only
/// in memory inside one request.
#[derive(Clone, Debug)]
pub enum Credential {
    /// Access token, maybe with a refresh token: every OAuth flow, and tokens
    /// the service mints for itself (GitHub App installation tokens).
    Token {
        access: Secret,
        refresh: Option<Secret>,
        expires_at: Option<u64>,
    },
    /// A key sent as-is (API keys, personal access tokens).
    Key(Secret),
    /// Username and password.
    Basic { username: String, password: Secret },
    /// Key ID and secret that sign each request (AWS SigV4).
    SigningSecret { key_id: String, secret: Secret },
    /// A client ID and secret the user typed, plus the token minted from them.
    ClientCredentials {
        client_id: String,
        client_secret: Secret,
        token: Option<(Secret, u64)>,
    },
}

impl Credential {
    pub fn expires_at(&self) -> Option<u64> {
        match self {
            Credential::Token { expires_at, .. } => *expires_at,
            Credential::ClientCredentials {
                token: Some((_, at)),
                ..
            } => Some(*at),
            _ => None,
        }
    }
}

/// A credential encrypted for one user and connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed(pub Vec<u8>);

/// How an OAuth client authenticates at the token endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientAuth {
    /// HTTP Basic (RFC 6749's default; every server must accept it).
    Basic,
    /// `client_id` and `client_secret` in the form body.
    Post,
    /// A public client: no secret (CIMD clients, some DCR clients).
    None,
}

/// One OAuth client registration.
#[derive(Clone, Debug)]
pub struct OAuthClient {
    pub id: ClientId,
    pub secret: Option<Secret>,
    pub auth: ClientAuth,
}

/// A provider's clients: the one new grants use, and retired ones that still
/// back live grants (Macro Connect's Gmail, Calendar, Docs and Sheets grants).
#[derive(Clone, Debug)]
pub struct ClientSet {
    pub current: OAuthClient,
    pub retired: Vec<OAuthClient>,
}

impl ClientSet {
    /// The client that issued a grant, current or retired.
    pub fn by_id(&self, id: &ClientId) -> Option<&OAuthClient> {
        std::iter::once(&self.current)
            .chain(self.retired.iter())
            .find(|c| &c.id == id)
    }
}

/// Secrets that belong to a provider, not a user: its OAuth clients, and keys
/// like a GitHub App's private key.
#[derive(Clone, Debug, Default)]
pub struct ProviderSecrets {
    pub clients: Option<ClientSet>,
    pub keys: BTreeMap<String, Secret>,
}

// ---------- Connections ----------

/// Facts learned while connecting that route and sign calls: `shop`,
/// `cloud_id`, `instance_url`, `installation_id`, MCP `server_url`, `region`.
/// Never secret.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionConfig(pub BTreeMap<String, String>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    /// What to show: an email address, a workspace name.
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Active,
    NeedsReauth,
}

/// A connection as callers see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub id: ConnectionId,
    pub user: MacroUserId,
    pub provider: ProviderId,
    pub account: Account,
    /// What the user actually granted.
    pub scopes: Vec<Scope>,
    pub status: Status,
}

/// A connection as stored.
#[derive(Clone, Debug)]
pub struct StoredConnection {
    pub connection: Connection,
    pub config: ConnectionConfig,
    pub sealed: Sealed,
    /// The client that issued this grant; refreshes must use the same one.
    pub client: Option<ClientId>,
    /// Outside the seal, so the core can refresh early without decrypting.
    pub expires_at: Option<u64>,
    /// When the sealed credential was obtained (Unix seconds); with
    /// `expires_at`, the token's lifetime, so a short-lived token is
    /// refreshed at half its life rather than as soon as it is within the
    /// sweep's horizon. `None` when unknown (rows written before it was
    /// kept, migrated grants): the horizon alone decides.
    pub issued_at: Option<u64>,
    /// Bumped on every credential change; writes compare-and-swap on it.
    pub version: u64,
}

// ---------- Connecting ----------

/// What to connect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectTarget {
    /// An app in the catalog.
    Provider(ProviderId),
    /// A remote MCP server the user named by URL.
    McpServer(Url),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectOptions {
    /// Extra scopes; empty means the provider's defaults.
    pub scopes: Vec<Scope>,
    /// Where the browser goes when the flow ends. Its origin must be registered.
    pub callback_url: Url,
}

/// A started connect flow: send the browser to `url`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectSession {
    pub id: SessionId,
    pub url: Url,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SessionOutcome {
    Pending,
    Connected(Connection),
    Failed { reason: String },
    Expired,
}

/// A connect flow as stored.
#[derive(Clone, Debug)]
pub struct StoredSession {
    pub id: SessionId,
    pub user: MacroUserId,
    pub target: ConnectTarget,
    pub scopes: Vec<Scope>,
    pub callback_url: Url,
    /// The connect method's memory between screens. Sealed by the repo adapter.
    pub state: FlowState,
    pub expires_at: u64,
    pub outcome: SessionOutcome,
}

/// What a connect method remembers between screens (PKCE verifier, `state`,
/// a shop typed earlier).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowState(pub Vec<u8>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub label: String,
    pub secret: bool,
    /// Kept in `ConnectionConfig` instead of the credential.
    pub config: bool,
    /// Shown under the field: help, or why the last value was refused.
    pub note: Option<String>,
}

/// One screen of a connect method.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Redirect(Url),
    Form(Vec<Field>),
}

/// What reached the hosted page.
#[derive(Clone, Debug)]
pub enum Input {
    Start,
    /// The browser arrived at the service's callback with these query parameters.
    Callback(BTreeMap<String, String>),
    Form(BTreeMap<String, Secret>),
}

/// What the hosted page does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    /// Show this step of the connect method.
    Step(Step),
    /// The flow ended (either way): send the browser to Macro's callback.
    Done { redirect: Url },
}

/// What a connect method hands back when it finishes.
#[derive(Clone, Debug)]
pub struct Grant {
    pub credential: Credential,
    pub config: ConnectionConfig,
    pub scopes: Vec<Scope>,
    pub client: Option<ClientId>,
}

// ---------- Calling ----------

/// A streamed body: the core's own boxed type, so the core doesn't depend on
/// axum or reqwest. axum wraps it with `Body::new`; reqwest's stream converts in.
pub type Body = http_body_util::combinators::UnsyncBoxBody<Bytes, BoxError>;
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Header marking a response as the service's own error, never the provider's.
pub const ERROR_HEADER: &str = "connector-error";

// ---------- Events and audit ----------

/// What disconnecting did about the grant at the provider. Deleting the
/// credential never revokes it upstream; only `Revoked` means the provider
/// ended it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevokeOutcome {
    /// The provider ended the grant (or said it was already gone).
    Revoked,
    /// Nothing could be sent: the provider can't revoke this grant (no
    /// revocation endpoint, a shared or public-client grant). It stays
    /// alive at the provider.
    NotRevocable,
    /// The provider refused the revoke, couldn't be reached, or the
    /// credential couldn't be read. The grant may still be alive.
    Failed,
}

impl RevokeOutcome {
    /// The snake_case name, as in JSON and spans.
    pub fn as_str(self) -> &'static str {
        match self {
            RevokeOutcome::Revoked => "revoked",
            RevokeOutcome::NotRevocable => "not_revocable",
            RevokeOutcome::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Connected(Connection),
    StatusChanged {
        user: MacroUserId,
        connection: ConnectionId,
        status: Status,
    },
    Disconnected {
        user: MacroUserId,
        connection: ConnectionId,
        /// What became of the grant at the provider; `None` in events sent
        /// before the service said.
        #[serde(default)]
        revoke: Option<RevokeOutcome>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    pub at: u64,
    pub user: MacroUserId,
    pub connection: ConnectionId,
    pub provider: ProviderId,
    pub method: String,
    pub host: String,
    pub path: String,
    pub status: u16,
    /// The agent acting for the user, from the caller's token.
    pub agent_id: Option<uuid::Uuid>,
    /// The routine the call is part of, from the caller's token.
    pub routine_id: Option<uuid::Uuid>,
    /// The caller's token's ID (`jti`).
    pub token_id: Option<uuid::Uuid>,
}

/// Who a request acts for, as a verified token says: the Macro user, and
/// what the audit records about the caller. `Caller::user` is a caller with
/// nothing but the user (no token fields).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub user: MacroUserId,
    /// The agent acting for the user.
    pub agent_id: Option<uuid::Uuid>,
    /// The routine the call is part of.
    pub routine_id: Option<uuid::Uuid>,
    /// The token's ID (`jti`).
    pub token_id: Option<uuid::Uuid>,
}

impl Caller {
    /// The user alone.
    pub fn user(user: MacroUserId) -> Caller {
        Caller {
            user,
            agent_id: None,
            routine_id: None,
            token_id: None,
        }
    }
}

// ---------- Errors ----------

/// Problems with the connection or the request, never the provider's answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Error {
    NotFound,
    NeedsReauth(ConnectionId),
    MissingScope {
        needed: Vec<Scope>,
    },
    RateLimited {
        retry_after_secs: u64,
    },
    /// Bad input; the message is for humans.
    Invalid(String),
    /// The service or the provider is unavailable; safe to retry.
    Unavailable,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

// ---------- Catalog view ----------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Provider {
    pub id: ProviderId,
    pub name: String,
    /// Whether callers talk to it as a REST API or as an MCP server.
    pub kind: ProviderKind,
    pub icon_url: Option<Url>,
    pub scopes: Vec<ScopeInfo>,
}

/// As in Nango: an MCP server is its own provider (`notion` and `notion-mcp`),
/// with its own grant and connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Api,
    Mcp,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScopeInfo {
    pub scope: Scope,
    pub description: String,
}
