//! The public types of the connectors crate.
//!
//! None of them names a source. Handles and [`Permitted`] have no public
//! constructor and cannot be deserialized: the resolver is the only code that
//! builds them, so holding one is proof that the rules allow its use.

use crate::serving::Notice;
use crate::source::{Actor, ApiConnection, McpConnection, Provider};
use macro_user_id::user_id::{AGENT_EMAIL_DOMAIN, MacroUserIdStr};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use url::Url;

#[cfg(test)]
mod test;

/// An integration's identity in the catalog: Macro's own slug for it,
/// stable forever (`integrations.integration_id`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConnectorId(String);

/// A string that is not an app slug.
#[derive(Debug, thiserror::Error)]
#[error("`{0}` is not an app slug")]
pub struct InvalidConnectorId(String);

impl ConnectorId {
    /// Accept an app slug: lowercase ASCII letters, digits, `_`, `-`.
    ///
    /// Rejects rather than repairs: a slug that is "cleaned up" into another
    /// valid slug names an app other than the one asked for.
    pub fn parse(slug: &str) -> Result<Self, InvalidConnectorId> {
        let valid = !slug.is_empty()
            && slug.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '_'
                    || character == '-'
            });
        if !valid {
            return Err(InvalidConnectorId(slug.to_owned()));
        }

        Ok(Self(slug.to_owned()))
    }

    /// What users call the integration when no source names it: the slug,
    /// each word capitalized, so `team_sheets` is "Team Sheets".
    pub fn display_name(&self) -> String {
        self.0
            .split(['_', '-'])
            .filter(|word| !word.is_empty())
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Accept an integration id from anything written outside the catalog
    /// (a pin, a session snapshot, a routine, a chip, an event, a route, a
    /// tool's input), reading a legacy product id as its integration
    /// ([`integration_slug`]): `google_drive` is `google`.
    ///
    /// The catalog and the sources use the strict [`Self::parse`], since
    /// their rows name exactly what they serve.
    pub fn from_legacy(slug: &str) -> Result<Self, InvalidConnectorId> {
        Self::parse(integration_slug(slug))
    }

    /// Whether this is a legacy product id ([`LEGACY_PRODUCTS`]): something
    /// that can no longer be connected, pinned or looked up on its own.
    pub fn is_legacy_product(&self) -> bool {
        integration_slug(&self.0) != self.0
    }

    /// The canonical slug.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Legacy product ids, each with the integration it is part of.
///
/// Products (an integration's endpoints, once catalog rows of their own) are
/// gone: an integration is one id, and connecting, pinning and looking up
/// take only that. These ids may still arrive from data written before, so
/// every reader of an id from outside the catalog maps them here
/// ([`ConnectorId::from_legacy`], [`integration_slug`]). Kept as long as
/// stored pins, routines, standing approvals, agent session snapshots or
/// transcripts (chips, events) may carry one. The web app and the SDK keep
/// a copy of this table.
pub const LEGACY_PRODUCTS: [(&str, &str); 9] = [
    ("google_docs", "google"),
    ("google_drive", "google"),
    ("google_sheets", "google"),
    ("microsoft_bookings", "microsoft"),
    ("microsoft_entra-id", "microsoft"),
    ("microsoft_excel", "microsoft"),
    ("microsoft_onedrive", "microsoft"),
    ("microsoft_onenote", "microsoft"),
    ("microsoft_sharepoint", "microsoft"),
];

/// The integration id `slug` names: its integration for a legacy product id
/// ([`LEGACY_PRODUCTS`]), else `slug` itself. For code that holds an id as
/// a string; [`ConnectorId::from_legacy`] parses one.
pub fn integration_slug(slug: &str) -> &str {
    LEGACY_PRODUCTS
        .iter()
        .find(|(product, _)| *product == slug)
        .map_or(slug, |(_, integration)| integration)
}

impl fmt::Display for ConnectorId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// An MCP server's address, normalized once so that two spellings of one
/// server compare equal.
///
/// A trailing slash does not change which server a URL names, so it is
/// dropped; the scheme and host are lowercased by URL parsing. The stored row
/// keeps the user's own spelling; this is only for identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerUrl(String);

/// A string that is not an absolute `http` or `https` URL.
#[derive(Debug, thiserror::Error)]
#[error("`{0}` is not an http(s) URL")]
pub struct InvalidServerUrl(String);

impl ServerUrl {
    /// Parse and normalize a server address.
    pub fn parse(url: &str) -> Result<Self, InvalidServerUrl> {
        let url = url.trim();
        let parsed = match Url::parse(url) {
            Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => parsed,
            _ => return Err(InvalidServerUrl(url.to_owned())),
        };

        Ok(Self(parsed.as_str().trim_end_matches('/').to_owned()))
    }

    /// The normalized address.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ServerUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// What a connection is to: a catalog app, or a server added by URL.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConnectorKey {
    /// A catalog app.
    App(ConnectorId),
    /// A server the user added by URL.
    Server(ServerUrl),
}

impl From<ConnectorId> for ConnectorKey {
    fn from(app: ConnectorId) -> Self {
        Self::App(app)
    }
}

impl From<ServerUrl> for ConnectorKey {
    fn from(url: ServerUrl) -> Self {
        Self::Server(url)
    }
}

impl fmt::Display for ConnectorKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::App(app) => app.fmt(formatter),
            Self::Server(url) => url.fmt(formatter),
        }
    }
}

/// Where a user stands with an app or server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// Usable.
    Connected,
    /// The user turned it off.
    Disabled,
    /// The user holds it, but its grant no longer works.
    NeedsReauth,
    /// Nothing usable: never connected, or held only through a source the
    /// rules ignore for this user.
    NotConnected,
}

/// What a connection can be used as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Surfaces {
    mcp: bool,
    api: bool,
    api_names_account: bool,
    api_downloads: bool,
}

impl Surfaces {
    /// Surfaces with MCP and API access as given, the API naming no account.
    pub const fn new(mcp: bool, api: bool) -> Self {
        Self {
            mcp,
            api,
            api_names_account: false,
            api_downloads: false,
        }
    }

    /// The same surfaces, their API connection naming the vendor account it
    /// reads when `names`.
    pub const fn naming_account(mut self, names: bool) -> Self {
        self.api_names_account = self.api && names;
        self
    }

    /// The same surfaces, their API connection downloading file contents
    /// byte for byte when `downloads`.
    pub const fn downloading(mut self, downloads: bool) -> Self {
        self.api_downloads = self.api && downloads;
        self
    }

    /// Whether it provides MCP tools.
    pub fn mcp(&self) -> bool {
        self.mcp
    }

    /// Whether it provides the app's REST API.
    pub fn api(&self) -> bool {
        self.api
    }

    /// Whether its REST API names the vendor account it reads, so a caller
    /// can tell later that the user switched accounts
    /// ([`ApiHandle::uses_same_credential`]).
    pub fn api_names_account(&self) -> bool {
        self.api_names_account
    }

    /// Whether its REST API downloads file contents byte for byte
    /// ([`ApiConnectionsService::call_bytes`](crate::service::ApiConnectionsService::call_bytes)).
    pub fn api_downloads(&self) -> bool {
        self.api_downloads
    }
}

/// What the user must do next to connect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectStep {
    /// Open this page in the browser.
    OpenUrl(Url),
    /// Open the embedded connect dialog with this short-lived token.
    EmbeddedDialog {
        /// The token the dialog opens with.
        token: String,
        /// RFC 3339 expiry of the token.
        expires_at: String,
        /// A page that opens the same flow in a browser tab.
        link: Url,
    },
    /// Open a hosted connect UI with this short-lived connect-session token
    /// (the web embeds it; native opens `link` in the browser).
    NangoConnect {
        /// The connect-session token the Connect UI opens with.
        token: String,
        /// RFC 3339 expiry of the token.
        expires_at: String,
        /// The hosted page that opens the same flow in a browser tab.
        link: Url,
    },
}

/// Whose connection is being made: the signed-in account's own, or a managed
/// account's (an owner connecting for their agent teammate).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectingFor {
    /// The signed-in account's own connection.
    Themselves,
    /// An account the signed-in person manages.
    ManagedAccount,
}

/// What removing a connection did at the vendor, where its source can tell.
/// Deleting Macro's row never revokes access by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum VendorRevocation {
    /// The vendor ended the grant.
    Revoked,
    /// Nothing could be sent: the vendor may still list access.
    NotRevocable,
    /// The vendor refused or couldn't be reached: it may still list access.
    Failed,
}

/// Where an OAuth authorization server sent the browser back after a
/// connect (RFC 6749 §4.1.2, RFC 9207): the web app's callback page posts it
/// as it arrived.
#[derive(Clone)]
pub struct ConnectRedirect {
    /// The flow's one-time `state`.
    pub state: String,
    /// The authorization code, on success.
    pub code: Option<String>,
    /// The issuer that answered (RFC 9207).
    pub iss: Option<String>,
    /// The error code, on failure (`access_denied`).
    pub error: Option<String>,
}

impl fmt::Debug for ConnectRedirect {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConnectRedirect")
            .field("iss", &self.iss)
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

/// Who is adding a server by URL, which decides the destinations allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddedBy {
    /// The user, in settings.
    User,
    /// An agent acting for the user. Macro later connects to the URL, so an
    /// agent may only add public `https` destinations.
    Agent,
}

/// Maximum byte length accepted for a custom MCP server's static API key.
const MAX_STATIC_API_KEY_LEN: usize = 8192;

/// Maximum byte length accepted for a custom MCP server's HTTP header name.
const MAX_STATIC_HEADER_NAME_LEN: usize = 128;

/// HTTP framing, hop-by-hop, and MCP transport headers that must not be
/// overridden by a custom API-key header.
const FORBIDDEN_STATIC_AUTH_HEADERS: &[&str] = &[
    "accept",
    "connection",
    "content-length",
    "content-type",
    "cookie",
    "host",
    "keep-alive",
    "mcp-protocol-version",
    "mcp-session-id",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Why static API-key authentication for a custom MCP server was rejected.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidServerAuth {
    /// The API key is empty (or contained only a `Bearer ` prefix).
    #[error("the API key is empty")]
    EmptyApiKey,
    /// The API key exceeds the maximum allowed length.
    #[error("the API key is too long")]
    ApiKeyTooLong,
    /// The API key contains control characters, newlines, or whitespace
    /// forbidden in an HTTP header value.
    #[error("the API key contains invalid header characters")]
    InvalidApiKey,
    /// The custom header name is not a valid HTTP header token or is too long.
    #[error("invalid header name")]
    InvalidHeaderName,
    /// The custom header name is reserved by HTTP or MCP transport framing.
    #[error("header `{0}` cannot be used for API key authentication")]
    ForbiddenHeaderName(String),
    /// Static API-key auth is only supported for custom MCP servers, not
    /// built-in or catalog apps.
    #[error("API key authentication is only supported for custom MCP servers")]
    UnsupportedForApp,
}

/// Non-secret authentication metadata for a custom MCP server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerAuth {
    /// OAuth 2.1 (or anonymous if the server allows unauthenticated requests).
    OAuth,
    /// Static API key / Bearer token.
    ApiKey {
        /// Custom header name (e.g. `x-api-key`), or `None` when sent as
        /// `Authorization: Bearer <key>`.
        header_name: Option<String>,
    },
}

/// Static API-key / Bearer-token credentials for a custom MCP server.
///
/// `Debug` redacts the secret; the raw key is never logged or returned in API
/// responses.
#[derive(Clone, PartialEq, Eq)]
pub struct StaticServerAuth {
    api_key: String,
    header_name: Option<String>,
}

impl StaticServerAuth {
    /// Validate and normalize a static API key and optional custom header name.
    ///
    /// - Rejects CR/LF/NUL/control characters to prevent header injection.
    /// - Treats a blank or `Authorization` (case-insensitive) header name as
    ///   default `Authorization: Bearer <key>` authentication.
    /// - For default Bearer auth, strips an accidental leading `Bearer `
    ///   prefix (case-insensitive) and rejects embedded whitespace.
    pub fn new(
        api_key: &str,
        header_name: Option<&str>,
    ) -> std::result::Result<Self, InvalidServerAuth> {
        let header_name = normalize_header_name(header_name)?;

        if api_key.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
            return Err(InvalidServerAuth::InvalidApiKey);
        }
        let trimmed = api_key.trim_matches(' ');
        let token = if header_name.is_none() {
            strip_bearer_prefix(trimmed)
        } else {
            trimmed
        };
        if token.is_empty() {
            return Err(InvalidServerAuth::EmptyApiKey);
        }
        if token.len() > MAX_STATIC_API_KEY_LEN {
            return Err(InvalidServerAuth::ApiKeyTooLong);
        }
        if header_name.is_none() && token.bytes().any(|byte| byte.is_ascii_whitespace()) {
            return Err(InvalidServerAuth::InvalidApiKey);
        }

        let wire_value = match &header_name {
            None => format!("Bearer {token}"),
            Some(_) => token.to_owned(),
        };
        http::HeaderValue::from_str(&wire_value).map_err(|_| InvalidServerAuth::InvalidApiKey)?;

        Ok(Self {
            api_key: token.to_owned(),
            header_name,
        })
    }

    /// The validated secret token (without any `Bearer ` prefix when using
    /// default `Authorization` auth).
    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// Custom lowercase HTTP header name, or `None` for default
    /// `Authorization: Bearer <key>`.
    pub fn header_name(&self) -> Option<&str> {
        self.header_name.as_deref()
    }

    /// Non-secret authentication metadata describing this credential.
    pub fn metadata(&self) -> ServerAuth {
        ServerAuth::ApiKey {
            header_name: self.header_name.clone(),
        }
    }
}

impl fmt::Debug for StaticServerAuth {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StaticServerAuth")
            .field("header_name", &self.header_name)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

/// Strip an accidental leading `Bearer ` prefix (case-insensitive) while
/// leaving tokens like `bearer_123` intact.
fn strip_bearer_prefix(value: &str) -> &str {
    if value.len() >= 6 && value[..6].eq_ignore_ascii_case("bearer") {
        let rest = &value[6..];
        if rest.is_empty() || rest.starts_with(' ') {
            return rest.trim_matches(' ');
        }
    }
    value
}

fn normalize_header_name(
    header_name: Option<&str>,
) -> std::result::Result<Option<String>, InvalidServerAuth> {
    let Some(raw) = header_name else {
        return Ok(None);
    };
    if raw.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
        return Err(InvalidServerAuth::InvalidHeaderName);
    }
    let trimmed = raw.trim_matches(' ');
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("authorization") {
        return Ok(None);
    }
    if trimmed.len() > MAX_STATIC_HEADER_NAME_LEN {
        return Err(InvalidServerAuth::InvalidHeaderName);
    }
    let parsed = http::header::HeaderName::from_bytes(trimmed.as_bytes())
        .map_err(|_| InvalidServerAuth::InvalidHeaderName)?;
    let canonical = parsed.as_str();
    if FORBIDDEN_STATIC_AUTH_HEADERS.contains(&canonical) {
        return Err(InvalidServerAuth::ForbiddenHeaderName(canonical.to_owned()));
    }
    Ok(Some(canonical.to_owned()))
}

/// One app or server as the web shows it. It never says which source holds
/// the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connector {
    key: ConnectorKey,
    name: String,
    status: Status,
    connectable: bool,
    surfaces: Surfaces,
    needs_more_access: bool,
    notices: Vec<Notice>,
    provider: Provider,
    icon_url: Option<String>,
    auth: Option<ServerAuth>,
}

impl Connector {
    /// A connector as the service reports it, provided by `provider`: the
    /// counted connection's source, or for an app not connected the source
    /// new connections to it go to.
    pub fn new(
        key: ConnectorKey,
        name: String,
        status: Status,
        connectable: bool,
        surfaces: Surfaces,
        provider: Provider,
    ) -> Self {
        Self {
            key,
            name,
            status,
            connectable,
            surfaces,
            needs_more_access: false,
            notices: Vec::new(),
            provider,
            icon_url: None,
            auth: None,
        }
    }

    /// Who provides it.
    pub fn provider(&self) -> Provider {
        self.provider
    }

    /// The same connector, carrying non-secret custom-server authentication
    /// metadata (`None` for catalog apps).
    #[must_use]
    pub fn with_auth(mut self, auth: Option<ServerAuth>) -> Self {
        self.auth = auth;
        self
    }

    /// How a server added by URL authenticates, or `None` for a catalog app.
    pub fn auth(&self) -> Option<&ServerAuth> {
        self.auth.as_ref()
    }

    /// The same connector, identified by `icon_url`: an absolute `https:` or
    /// `data:image/` URL.
    #[must_use]
    pub fn with_icon(mut self, icon_url: Option<String>) -> Self {
        self.icon_url = icon_url;
        self
    }

    /// Its icon: for a catalog app its source's icon for it, for a server
    /// added by URL the server's own; `None` only where the catalog row's
    /// source could not be read.
    pub fn icon_url(&self) -> Option<&str> {
        self.icon_url.as_deref()
    }

    /// The same connector, showing `notices` from the catalog (an outage, a
    /// nudge to reconnect, a forced reconnect). They never name a source.
    #[must_use]
    pub fn with_notices(mut self, notices: Vec<Notice>) -> Self {
        self.notices = notices;
        self
    }

    /// What the catalog tells the user about this connection.
    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// The same connector, marked as needing more access when `needs`: a
    /// call was refused for a scope its grant lacks, and connecting again
    /// steps it up. It stays usable meanwhile.
    #[must_use]
    pub fn needing_more_access(mut self, needs: bool) -> Self {
        self.needs_more_access = needs;
        self
    }

    /// Whether connecting again would grant access a call was refused for.
    pub fn needs_more_access(&self) -> bool {
        self.needs_more_access
    }

    /// The app or server.
    pub fn key(&self) -> &ConnectorKey {
        &self.key
    }

    /// Its display name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the user stands with it.
    pub fn status(&self) -> Status {
        self.status
    }

    /// Whether the user can connect it from here.
    pub fn connectable(&self) -> bool {
        self.connectable
    }

    /// What the connection provides, or would provide once connected.
    pub fn surfaces(&self) -> Surfaces {
        self.surfaces
    }
}

/// A finished connect flow: whose connection it is, and what it connected
/// as the user's listing shows it (one server, or every app a connection at
/// a shared address counts for).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedConnect {
    user: MacroUserIdStr<'static>,
    connectors: Vec<Connector>,
}

impl FinishedConnect {
    pub(crate) fn new(user: MacroUserIdStr<'static>, connectors: Vec<Connector>) -> Self {
        Self { user, connectors }
    }

    /// Whose connection it is.
    pub fn user(&self) -> &MacroUserIdStr<'static> {
        &self.user
    }

    /// What it connected, never empty.
    pub fn connectors(&self) -> &[Connector] {
        &self.connectors
    }
}

/// Which apps an agent may reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// Every connection the owner has.
    All,
    /// Exactly these apps, connected or not, and no server added by URL.
    Apps(Vec<ConnectorId>),
}

impl Selection {
    fn allows(&self, key: &ConnectorKey) -> bool {
        match (self, key) {
            (Self::All, _) => true,
            (Self::Apps(apps), ConnectorKey::App(app)) => apps.contains(app),
            (Self::Apps(_), ConnectorKey::Server(_)) => false,
        }
    }

    /// The narrower of two selections.
    fn narrowed(&self, other: &Selection) -> Selection {
        match (self, other) {
            (Self::All, other) => other.clone(),
            (this, Self::All) => this.clone(),
            (Self::Apps(apps), Self::Apps(others)) => Self::Apps(
                apps.iter()
                    .filter(|app| others.contains(app))
                    .cloned()
                    .collect(),
            ),
        }
    }
}

/// What a caller looks for among a user's connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sought<'a> {
    /// One app.
    App(&'a ConnectorId),
    /// The servers added by URL.
    Servers,
}

/// Proof that a connection may be dialed for MCP tools: the user holds it,
/// it is enabled and authorized, and it is the connection the rules count.
/// `Server` is the live session a dial opens; the core never looks inside it.
pub struct McpHandle<Server> {
    key: ConnectorKey,
    name: String,
    connection: Arc<dyn McpConnection<Server>>,
    owner: MacroUserIdStr<'static>,
    actor: Actor,
}

// Written out: a derive would require `Server: Clone`, and only the `Arc` is cloned.
impl<Server> Clone for McpHandle<Server> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            name: self.name.clone(),
            connection: Arc::clone(&self.connection),
            owner: self.owner.clone(),
            actor: self.actor.clone(),
        }
    }
}

impl<Server> McpHandle<Server> {
    pub(crate) fn new(
        key: ConnectorKey,
        name: String,
        connection: Arc<dyn McpConnection<Server>>,
        owner: MacroUserIdStr<'static>,
        actor: Actor,
    ) -> Self {
        Self {
            key,
            name,
            connection,
            owner,
            actor,
        }
    }

    /// Who its tool calls are recorded as made by.
    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    /// Who its calls are for and what they reach, at `endpoint`.
    pub(crate) fn scope(&self, endpoint: crate::served::Endpoint) -> crate::served::CallScope {
        crate::served::CallScope::new(&self.owner, self.actor.clone(), &self.key, endpoint)
    }

    /// The app or server it connects to.
    pub fn key(&self) -> &ConnectorKey {
        &self.key
    }

    /// The display name its tools are listed under.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The source's connection, to dial or address.
    pub(crate) fn connection(&self) -> &Arc<dyn McpConnection<Server>> {
        &self.connection
    }
}

impl<Server> fmt::Debug for McpHandle<Server> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("McpHandle")
            .field("key", &self.key)
            .field("name", &self.name)
            .field("actor", &self.actor)
            .finish_non_exhaustive()
    }
}

/// Proof that a connection may call its app's REST API: the same connection
/// the rules count for MCP, from a source that provides an API for the app.
#[derive(Clone)]
pub struct ApiHandle {
    user: MacroUserIdStr<'static>,
    app: ConnectorId,
    connection: Arc<dyn ApiConnection>,
    actor: Actor,
}

impl ApiHandle {
    pub(crate) fn new(
        user: MacroUserIdStr<'static>,
        app: ConnectorId,
        connection: Arc<dyn ApiConnection>,
        actor: Actor,
    ) -> Self {
        Self {
            user,
            app,
            connection,
            actor,
        }
    }

    /// Who its calls are recorded as made by.
    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    /// The user whose connection it is.
    pub fn user(&self) -> &MacroUserIdStr<'static> {
        &self.user
    }

    /// The app whose API it calls.
    pub fn app(&self) -> &ConnectorId {
        &self.app
    }

    /// Whether the source names the vendor credential, so a later resolution
    /// can be compared with [`Self::uses_same_credential`]. Without one, two
    /// resolutions of one grant never compare equal.
    pub fn has_credential_identity(&self) -> bool {
        self.connection.traits().identity.is_some()
    }

    /// Whether the connection downloads file contents byte for byte
    /// ([`ApiConnectionsService::call_bytes`](crate::service::ApiConnectionsService::call_bytes)).
    pub fn downloads_bytes(&self) -> bool {
        self.connection.traits().downloads
    }

    /// Whether both resolutions identify the same vendor credential.
    pub fn uses_same_credential(&self, other: &Self) -> bool {
        self.user == other.user
            && self.app == other.app
            && self
                .connection
                .traits()
                .identity
                .is_some_and(|identity| other.connection.traits().identity == Some(identity))
    }

    /// The source's connection, to call through.
    pub(crate) fn connection(&self) -> &Arc<dyn ApiConnection> {
        &self.connection
    }
}

impl fmt::Debug for ApiHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ApiHandle")
            .field("app", &self.app)
            .field("actor", &self.actor)
            .finish_non_exhaustive()
    }
}

/// Proof that a session's scope allows a destination. Only
/// [`McpConnections::permit`] and [`McpConnections::permit_unconnected`]
/// build one.
///
/// From `permit`, the destination is connected. From `permit_unconnected`,
/// it is an app the user cannot use yet, which
/// [`McpConnectionsService::upstream`](crate::service::McpConnectionsService::upstream)
/// still addresses for them where the app's counted source can: listing its
/// tools then works, and calling one is the caller's to answer with how to
/// connect it.
pub struct Permitted<'a, Server> {
    user: &'a MacroUserIdStr<'static>,
    reach: Reach<'a, Server>,
}

enum Reach<'a, Server> {
    /// A connection the rules count and allow.
    Connected(&'a McpHandle<Server>),
    /// An app in scope the user holds no usable connection to.
    Unconnected(ConnectorKey),
}

// Clone and Debug written out so they do not require `Server: Clone + Debug`.
impl<Server> Clone for Permitted<'_, Server> {
    fn clone(&self) -> Self {
        Self {
            user: self.user,
            reach: self.reach.clone(),
        }
    }
}

impl<Server> fmt::Debug for Permitted<'_, Server> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Permitted")
            .field("user", &self.user)
            .field("reach", &self.reach)
            .finish()
    }
}

impl<Server> Clone for Reach<'_, Server> {
    fn clone(&self) -> Self {
        match self {
            Self::Connected(handle) => Self::Connected(handle),
            Self::Unconnected(key) => Self::Unconnected(key.clone()),
        }
    }
}

impl<Server> fmt::Debug for Reach<'_, Server> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connected(handle) => formatter.debug_tuple("Connected").field(handle).finish(),
            Self::Unconnected(key) => formatter.debug_tuple("Unconnected").field(key).finish(),
        }
    }
}

impl<'a, Server> Permitted<'a, Server> {
    /// The permitted app or server.
    pub fn key(&self) -> &ConnectorKey {
        match &self.reach {
            Reach::Connected(handle) => &handle.key,
            Reach::Unconnected(key) => key,
        }
    }

    /// Whether the user has a usable connection to it. When not, its
    /// upstream (if it has one) lists tools but must not be sent a call.
    pub fn is_connected(&self) -> bool {
        matches!(self.reach, Reach::Connected(_))
    }

    /// The user the destination is reached for.
    pub(crate) fn user(&self) -> &'a MacroUserIdStr<'static> {
        self.user
    }

    /// The permitted connection; `None` for a destination the user cannot
    /// use yet.
    pub(crate) fn handle(&self) -> Option<&'a McpHandle<Server>> {
        match &self.reach {
            Reach::Connected(handle) => Some(handle),
            Reach::Unconnected(_) => None,
        }
    }
}

/// Why [`McpConnections::permit`] refused a destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PermitRefused {
    /// The agent was not given this app.
    #[error("the agent was not given this app")]
    OutOfScope,
    /// The agent may reach it, but the user has no usable connection to it;
    /// the caller answers with how to connect.
    #[error("the app is not usable: {0:?}")]
    NotUsable(Status),
}

/// One app or server in a user's answer.
pub(crate) struct Resolved<Server> {
    pub(crate) key: ConnectorKey,
    pub(crate) name: String,
    pub(crate) status: Status,
    pub(crate) surfaces: Surfaces,
    pub(crate) mcp: Option<McpHandle<Server>>,
    /// A call was refused for a scope the grant lacks: connecting again
    /// steps it up.
    pub(crate) needs_more_access: bool,
    /// Non-secret authentication metadata for a server added by URL.
    pub(crate) auth: Option<ServerAuth>,
}

// Clone and Debug written out so they do not require `Server: Clone + Debug`.
impl<Server> Clone for Resolved<Server> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            name: self.name.clone(),
            status: self.status,
            surfaces: self.surfaces,
            mcp: self.mcp.clone(),
            needs_more_access: self.needs_more_access,
            auth: self.auth.clone(),
        }
    }
}

impl<Server> fmt::Debug for Resolved<Server> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Resolved")
            .field("key", &self.key)
            .field("name", &self.name)
            .field("status", &self.status)
            .field("surfaces", &self.surfaces)
            .field("mcp", &self.mcp)
            .field("needs_more_access", &self.needs_more_access)
            .field("auth", &self.auth)
            .finish()
    }
}

/// Everything one user has, already decided by the rules, optionally narrowed
/// to what an agent was given.
pub struct McpConnections<Server> {
    user: MacroUserIdStr<'static>,
    resolved: Vec<Resolved<Server>>,
    /// Products (endpoints `part_of` another integration) the user holds no
    /// connection to of their own, each with the parent whose counted
    /// connection serves it: connecting a product connects its parent.
    parents: BTreeMap<ConnectorKey, ConnectorKey>,
    scope: Selection,
}

// Clone and Debug written out so they do not require `Server: Clone + Debug`.
impl<Server> Clone for McpConnections<Server> {
    fn clone(&self) -> Self {
        Self {
            user: self.user.clone(),
            resolved: self.resolved.clone(),
            parents: self.parents.clone(),
            scope: self.scope.clone(),
        }
    }
}

impl<Server> fmt::Debug for McpConnections<Server> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("McpConnections")
            .field("user", &self.user)
            .field("resolved", &self.resolved)
            .field("parents", &self.parents)
            .field("scope", &self.scope)
            .finish()
    }
}

impl<Server> McpConnections<Server> {
    /// The resolver's answer. `resolved` holds at most one entry per key.
    pub(crate) fn new(user: MacroUserIdStr<'static>, resolved: Vec<Resolved<Server>>) -> Self {
        Self {
            user,
            resolved,
            parents: BTreeMap::new(),
            scope: Selection::All,
        }
    }

    /// Products answered for by their parent's connection, as the resolver
    /// found them: each product key with its parent's key.
    pub(crate) fn with_parents(mut self, parents: BTreeMap<ConnectorKey, ConnectorKey>) -> Self {
        self.parents = parents;
        self
    }

    /// The user this answer is for.
    pub fn user(&self) -> &MacroUserIdStr<'static> {
        &self.user
    }

    /// Where the user stands with an app or server. Scope does not change a
    /// status; it changes what may be reached.
    ///
    /// A product with no connection of its own stands where its parent's
    /// connection does, since connecting the product connects the parent.
    pub fn status(&self, key: &ConnectorKey) -> Status {
        self.counting(key)
            .map_or(Status::NotConnected, |resolved| resolved.status)
    }

    /// The display name of the usable connection that counts for `key` in
    /// this scope: its own, or for a product its parent's. `None` when the
    /// user cannot use it.
    pub fn connected_name(&self, key: &ConnectorKey) -> Option<&str> {
        if !self.scope.allows(key) {
            return None;
        }
        self.counting(key)
            .filter(|resolved| resolved.status == Status::Connected)
            .and_then(|resolved| resolved.mcp.as_ref())
            .map(|handle| handle.name())
    }

    /// The connections that may be dialed for MCP tools, within scope.
    pub fn handles(&self) -> impl Iterator<Item = &McpHandle<Server>> {
        self.resolved
            .iter()
            .filter(|resolved| self.scope.allows(&resolved.key))
            .filter_map(|resolved| resolved.mcp.as_ref())
    }

    /// What a session in this scope is told it can address: every app it was
    /// given, connected or not, so a call can ask to connect; or, given
    /// everything, every connection that may be dialed, once each. One
    /// connection can count for several apps (a server at an address
    /// several apps share); it is advertised under the first of
    /// them, so its tools are not listed twice under two names.
    pub fn destinations(&self) -> Vec<ConnectorKey> {
        match &self.scope {
            Selection::All => {
                let mut advertised: Vec<&McpHandle<Server>> = Vec::new();
                for handle in self.handles() {
                    let shared = advertised
                        .iter()
                        .any(|held| Arc::ptr_eq(&held.connection, &handle.connection));
                    if !shared {
                        advertised.push(handle);
                    }
                }
                advertised
                    .into_iter()
                    .map(|handle| handle.key.clone())
                    .collect()
            }
            Selection::Apps(apps) => apps.iter().cloned().map(ConnectorKey::App).collect(),
        }
    }

    /// The same answer narrowed to what an agent was given.
    pub fn scoped(&self, selection: &Selection) -> Self {
        Self {
            user: self.user.clone(),
            resolved: self.resolved.clone(),
            parents: self.parents.clone(),
            scope: self.scope.narrowed(selection),
        }
    }

    /// Proof that `key` may be reached in this scope.
    ///
    /// An app outside the scope is refused outright. An app in scope that is
    /// not connected is refused with its status, so the caller can answer
    /// with how to connect it.
    pub fn permit(&self, key: &ConnectorKey) -> Result<Permitted<'_, Server>, PermitRefused> {
        if !self.scope.allows(key) {
            return Err(PermitRefused::OutOfScope);
        }

        let Some(resolved) = self.find(key) else {
            return Err(PermitRefused::NotUsable(Status::NotConnected));
        };
        match &resolved.mcp {
            Some(handle) => Ok(Permitted {
                user: &self.user,
                reach: Reach::Connected(handle),
            }),
            None => Err(PermitRefused::NotUsable(resolved.status)),
        }
    }

    /// Proof that `key`, an app in scope the user cannot use yet (never
    /// connected, or turned off), may still be addressed for them, so a
    /// client can list its tools before they connect it.
    ///
    /// Whether it can be addressed is the app's counted source's to say:
    /// [`McpConnectionsService::upstream`](crate::service::McpConnectionsService::upstream)
    /// refuses one whose source needs the user's own connection to reach it.
    /// An app outside the scope is refused outright, a server added by URL
    /// is never addressable without its row, and an app the user can use is
    /// permitted as [`Self::permit`] permits it.
    pub fn permit_unconnected(
        &self,
        key: &ConnectorKey,
    ) -> Result<Permitted<'_, Server>, PermitRefused> {
        match self.permit(key) {
            Err(PermitRefused::NotUsable(_)) if matches!(key, ConnectorKey::App(_)) => {
                Ok(Permitted {
                    user: &self.user,
                    reach: Reach::Unconnected(key.clone()),
                })
            }
            answer => answer,
        }
    }

    /// Every app and server the user holds through a counted source, in
    /// scope or not.
    pub(crate) fn resolved(&self) -> &[Resolved<Server>] {
        &self.resolved
    }

    fn find(&self, key: &ConnectorKey) -> Option<&Resolved<Server>> {
        self.resolved.iter().find(|resolved| resolved.key == *key)
    }

    /// What counts for `key`: its own resolution, else, for a product, its
    /// parent's.
    fn counting(&self, key: &ConnectorKey) -> Option<&Resolved<Server>> {
        self.find(key)
            .or_else(|| self.parents.get(key).and_then(|parent| self.find(parent)))
    }
}

/// Where the egress proxy sends a sandbox's MCP request, and what it stamps
/// on it. The bearer is a secret: it never reaches the sandbox, and `Debug`
/// does not print it.
#[derive(Clone)]
pub struct Upstream {
    url: Url,
    bearer: Option<String>,
    headers: http::HeaderMap,
    signer: Option<Arc<dyn RequestSigner>>,
    on_failure: Option<UpstreamFailed>,
    by: crate::served::ServedBy,
    /// The named endpoint (MCP server) of its integration this addresses,
    /// where the source names one.
    endpoint: Option<crate::serving::EndpointName>,
    /// Every endpoint of an integration that has more than one, each its
    /// own upstream: the proxy serves their tools as one server and sends
    /// each call to the endpoint that listed its tool. Empty for an
    /// integration reached at one address.
    endpoints: Vec<Upstream>,
}

/// What a source hands out with an [`Upstream`] it caches (an agent
/// session), so the egress proxy can tell it a call through the upstream
/// failed in a way that says the upstream itself may be dead: a 401 or 403,
/// a 5xx, or no answer at all. The source then stops handing it out, and
/// the next request gets a fresh one. Never fails anything.
#[derive(Clone)]
pub struct UpstreamFailed(Arc<dyn Fn() + Send + Sync>);

impl UpstreamFailed {
    /// Run `report` whenever a call through the upstream fails.
    pub fn new(report: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(report))
    }

    /// Tell the source a call through its upstream failed.
    pub fn report(&self) {
        (self.0)();
    }

    /// Whether an answer with `status` says the upstream may be dead: a
    /// refused credential (401, 403) or a server failing (5xx). Any other
    /// answer is the upstream working.
    pub fn status_fails(status: http::StatusCode) -> bool {
        status == http::StatusCode::UNAUTHORIZED
            || status == http::StatusCode::FORBIDDEN
            || status.is_server_error()
    }
}

impl fmt::Debug for UpstreamFailed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("UpstreamFailed")
    }
}

/// Signs each request to an upstream that no fixed bearer can authorize
/// (the connector service's DPoP-bound tokens).
pub use mcp_toolset::signed::RequestSigner;

impl Upstream {
    /// The upstream at `url`, called with `bearer` and the extra `headers` a
    /// source needs, served by `by`. Built by the sources only.
    pub fn new(
        url: Url,
        bearer: Option<String>,
        headers: http::HeaderMap,
        by: crate::served::ServedBy,
    ) -> Self {
        Self {
            url,
            bearer,
            headers,
            signer: None,
            on_failure: None,
            by,
            endpoint: None,
            endpoints: Vec::new(),
        }
    }

    /// The same upstream, naming the endpoint of its integration it
    /// addresses.
    #[must_use]
    pub fn at_endpoint(mut self, endpoint: crate::serving::EndpointName) -> Self {
        self.endpoint = Some(endpoint);
        self
    }

    /// The endpoint of its integration this addresses, if named.
    pub fn endpoint(&self) -> Option<&crate::serving::EndpointName> {
        self.endpoint.as_ref()
    }

    /// The same upstream, standing for every one of `endpoints`: an
    /// integration whose tools are served from more than one address.
    #[must_use]
    pub fn with_endpoints(mut self, endpoints: Vec<Upstream>) -> Self {
        self.endpoints = endpoints;
        self
    }

    /// Every endpoint of an integration served from more than one address;
    /// empty when [`Self::url`] is the only one.
    pub fn endpoints(&self) -> &[Upstream] {
        &self.endpoints
    }

    /// The same upstream, telling `on_failure` when a call through it fails.
    #[must_use]
    pub fn reporting_failures_to(mut self, on_failure: UpstreamFailed) -> Self {
        self.on_failure = Some(on_failure);
        self
    }

    /// Who to tell when a call through this upstream fails, if anyone.
    pub fn on_failure(&self) -> Option<&UpstreamFailed> {
        self.on_failure.as_ref()
    }

    /// The upstream at `url` whose every request `signer` signs, with the
    /// extra `headers` that address it, served by `by`.
    pub fn signed(
        url: Url,
        signer: Arc<dyn RequestSigner>,
        headers: http::HeaderMap,
        by: crate::served::ServedBy,
    ) -> Self {
        Self {
            url,
            bearer: None,
            headers,
            signer: Some(signer),
            on_failure: None,
            by,
            endpoint: None,
            endpoints: Vec::new(),
        }
    }

    /// Who serves calls through it: the egress proxy records each exchange
    /// with it.
    pub fn served_by(&self) -> &crate::served::ServedBy {
        &self.by
    }

    /// The per-request signer, for an upstream no fixed bearer authorizes.
    pub fn signer(&self) -> Option<&Arc<dyn RequestSigner>> {
        self.signer.as_ref()
    }

    /// The upstream MCP endpoint.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// The bearer token for `Authorization`, or `None` for a server that
    /// takes anonymous requests.
    pub fn bearer(&self) -> Option<&str> {
        self.bearer.as_deref()
    }

    /// Headers that scope the call to the user and app.
    pub fn headers(&self) -> &http::HeaderMap {
        &self.headers
    }
}

impl fmt::Debug for Upstream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Upstream")
            .field("url", &self.url)
            .field("bearer", &self.bearer.as_ref().map(|_| "<redacted>"))
            .field("signed", &self.signer.is_some())
            .field("reports_failures", &self.on_failure.is_some())
            .field("by", &self.by)
            .field("endpoint", &self.endpoint)
            .field("endpoints", &self.endpoints.len())
            .finish_non_exhaustive()
    }
}

/// A request to a connected app's own REST API.
#[derive(Clone, Debug)]
pub struct ApiRequest {
    /// The HTTP method.
    pub method: http::Method,
    /// The absolute URL, e.g. `https://api.example.com/v1/search`.
    pub url: String,
    /// Upstream headers, never `Authorization`.
    pub headers: http::HeaderMap,
    /// A JSON body, if any.
    pub body: Option<serde_json::Value>,
}

/// A connected app's answer, whatever its status. Never log the body: some
/// apps return secrets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiResponse {
    /// The HTTP status.
    pub status: http::StatusCode,
    /// The app's response headers.
    pub headers: http::HeaderMap,
    /// The response body.
    pub body: String,
}

impl ApiResponse {
    /// How long the app asked callers to wait, from a `Retry-After` header
    /// in seconds or as an HTTP date (RFC 9110 §10.2.3); a date already past
    /// is no wait.
    pub fn retry_after(&self) -> Option<std::time::Duration> {
        retry_after(&self.headers, std::time::SystemTime::now())
    }

    #[cfg(test)]
    fn retry_after_from(&self, now: std::time::SystemTime) -> Option<std::time::Duration> {
        retry_after(&self.headers, now)
    }
}

/// A connected app's answer with its body exactly as sent, for downloads
/// (file contents, exports) that are not text. Never log the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiBytesResponse {
    /// The HTTP status.
    pub status: http::StatusCode,
    /// The app's response headers.
    pub headers: http::HeaderMap,
    /// The response body, byte for byte. Empty when `over_limit`.
    pub body: Vec<u8>,
    /// The body was longer than the caller's limit, so it was not read to
    /// the end and is dropped.
    pub over_limit: bool,
}

impl ApiBytesResponse {
    /// How long the app asked callers to wait, as [`ApiResponse::retry_after`]
    /// reads it.
    pub fn retry_after(&self) -> Option<std::time::Duration> {
        retry_after(&self.headers, std::time::SystemTime::now())
    }
}

impl From<ApiResponse> for ApiBytesResponse {
    fn from(response: ApiResponse) -> Self {
        Self {
            status: response.status,
            headers: response.headers,
            body: response.body.into_bytes(),
            over_limit: false,
        }
    }
}

/// A `Retry-After` header's wait, in seconds or as an HTTP date (any form
/// RFC 9110 has recipients accept); a date already past is no wait.
fn retry_after(
    headers: &http::HeaderMap,
    now: std::time::SystemTime,
) -> Option<std::time::Duration> {
    let value = headers
        .get(http::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim();
    if let Ok(seconds) = value.parse() {
        return Some(std::time::Duration::from_secs(seconds));
    }
    let at = httpdate::parse_http_date(value).ok()?;
    Some(at.duration_since(now).unwrap_or_default())
}

/// An agent teammate's account: the only kind whose connections are all
/// removed at once, when the teammate is removed. A person's account is never
/// one, so a person's connections are only removed one at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentAccount(MacroUserIdStr<'static>);

impl AgentAccount {
    /// `user`, when it is an agent teammate's account.
    pub fn new(user: MacroUserIdStr<'static>) -> Option<Self> {
        is_agent_account(&user).then_some(Self(user))
    }

    /// The account's user id.
    pub fn user(&self) -> &MacroUserIdStr<'static> {
        &self.0
    }
}

/// An app the user held a connection to at a retired source and does not
/// hold a working connection to now: what they had before, to connect
/// again. Never says which source held it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviousApp {
    /// The integration to connect: an endpoint of another integration is
    /// that integration (Drive is Google).
    pub app: ConnectorId,
    /// What users call it.
    pub name: String,
    /// Its icon, if any.
    pub icon_url: Option<String>,
    /// Whether connecting it goes anywhere now; false when Macro no longer
    /// offers it.
    pub connectable: bool,
}

/// What removing every connection of an agent account did. Both halves can
/// be set: the connections that went are reported even when another stayed.
#[derive(Debug)]
pub struct ClosedConnections {
    /// The connections removed.
    pub removed: Vec<ConnectorKey>,
    /// The first failure that left a connection in place; calling again
    /// removes what is left.
    pub failure: Option<ConnectorsError>,
}

/// Whether `user` is an agent teammate's account, the only kind someone
/// else can manage. A person's account never is.
pub fn is_agent_account(user: &MacroUserIdStr<'_>) -> bool {
    user.as_ref()
        .rsplit_once('@')
        .is_some_and(|(_, domain)| domain.eq_ignore_ascii_case(AGENT_EMAIL_DOMAIN))
}

/// Why a connectors service call failed.
#[derive(Debug, thiserror::Error)]
pub enum ConnectorsError {
    /// The app is not in the catalog.
    #[error("{0} is not in the catalog")]
    UnknownApp(ConnectorId),
    /// The user holds no connection to this app or server.
    #[error("no connection to {0}")]
    NotFound(ConnectorKey),
    /// The connection's grant stopped working while it was being used.
    #[error("the connection to {0} must be authorized again")]
    NeedsReauth(ConnectorKey),
    /// An agent tried to add a server that is not public `https`.
    #[error("`{0}` is not a public https URL")]
    NonPublicServer(ServerUrl),
    /// A server an owner adds for their agent teammate must be `https`:
    /// the teammate's calls carry its credentials, which Macro never sends in
    /// cleartext, so a plain `http` server could never be called.
    #[error("`{0}` is not an https URL; MCP servers are reached over https only")]
    NotHttps(ServerUrl),
    /// This connection can only be made by the account signed in to the
    /// browser (an account link), so nobody makes it for another.
    #[error("{0} can only be connected by the signed-in account itself")]
    SignedInAccountOnly(ConnectorKey),
    /// The authorization server refused how Macro asked it to connect (its
    /// client or request settings): nothing the user does fixes it.
    #[error("the connect could not be started: {0:?}")]
    ConnectMisconfigured(rootcause::Report),
    /// The display name is empty.
    #[error("the name is empty")]
    EmptyName,
    /// Static API-key authentication for a custom server is invalid or not
    /// allowed for this target.
    #[error(transparent)]
    InvalidServerAuth(#[from] InvalidServerAuth),
    /// The custom MCP server does not advertise OAuth discovery/registration
    /// (for example, it requires a static API key).
    #[error("this server does not support OAuth sign-in; configure an API key instead")]
    OAuthNotSupported,
    /// A connect redirect names no flow this user started (unknown,
    /// expired or already finished).
    #[error("no such connect flow")]
    UnknownConnect,
    /// The authorization server refused the connect, or its redirect does
    /// not check out.
    #[error("the connect was refused: {0}")]
    RefusedConnect(String),
    /// A provider a source goes through is down or throttling:
    /// retrying later can help.
    #[error("connectors upstream error: {report:?}")]
    Upstream {
        /// The outage, named the way users know the provider.
        error: upstream_error::UpstreamError,
        /// What failed, for diagnostics only.
        report: rootcause::Report,
    },
    /// A source's store or vendor failed.
    #[error("connectors internal error: {0:?}")]
    Internal(rootcause::Report),
}

/// A source's failure: an outage when a provider's
/// [`UpstreamError`](upstream_error::UpstreamError) caused it, internal
/// otherwise.
impl From<rootcause::Report> for ConnectorsError {
    fn from(report: rootcause::Report) -> Self {
        let outage = report.iter_reports().find_map(|report| {
            report
                .downcast_current_context::<upstream_error::UpstreamError>()
                .copied()
        });
        match outage {
            Some(error) => Self::Upstream { error, report },
            None => Self::Internal(report),
        }
    }
}

/// The result of a connectors service call.
pub type Result<T, E = ConnectorsError> = std::result::Result<T, E>;
