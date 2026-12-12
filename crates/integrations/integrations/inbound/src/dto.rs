//! What the `/connectors` API sends and receives.
//!
//! # The connector key
//!
//! Every app and server has one stable, URL-safe key string, `{kind}/{id}`,
//! which is also its path under `/connectors/`:
//!
//! - an app: `app/{slug}`, the app's slug (`app/linear`);
//! - a server added by URL: `server/{id}`, where `id` is the server's
//!   normalized URL in unpadded base64url (RFC 4648 §5), so it never needs
//!   escaping (`https://mcp.example.com/mcp` is
//!   `server/aHR0cHM6Ly9tY3AuZXhhbXBsZS5jb20vbWNw`).
//!
//! Clients use the key as given and never build one, except
//! `app/{slug}` from a catalog entry's slug.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use integrations_core::discovery::{Availability, CatalogApp};
use integrations_core::models::{
    ConnectStep, Connector, ConnectorId, ConnectorKey, InvalidConnectorId, InvalidServerAuth,
    InvalidServerUrl, ServerAuth, ServerUrl, StaticServerAuth,
};
use integrations_core::serving::{Notice, NoticeKind};
use integrations_core::source::Provider;
pub use integrations_core::tools::ConnectorStatus;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use utoipa::{IntoParams, ToSchema};

#[cfg(test)]
mod test;

/// Which kind of connector a key names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConnectorKind {
    /// A catalog app.
    App,
    /// A server added by URL.
    Server,
}

impl fmt::Display for ConnectorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::App => "app",
            Self::Server => "server",
        })
    }
}

/// A connector key as it appears in a path: `/connectors/{kind}/{id}`.
#[derive(Clone, Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct ConnectorPath {
    /// `app` or `server`.
    kind: ConnectorKind,
    /// The app's slug, or the server's URL in unpadded base64url.
    id: String,
}

/// A connector of an account the caller manages, as it appears in a path:
/// `/teammates/{account}/connectors/{kind}/{id}`.
#[derive(Clone, Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct ManagedConnectorPath {
    /// The managed account's Macro user id.
    pub(crate) account: String,
    /// `app` or `server`.
    kind: ConnectorKind,
    /// The app's slug, or the server's URL in unpadded base64url.
    id: String,
}

impl ManagedConnectorPath {
    /// The connector part of the path.
    pub(crate) fn connector(&self) -> ConnectorPath {
        ConnectorPath {
            kind: self.kind,
            id: self.id.clone(),
        }
    }
}

/// A key string that names no app or server.
#[derive(Debug, thiserror::Error)]
pub enum InvalidKey {
    /// The app part is not a slug.
    #[error(transparent)]
    App(#[from] InvalidConnectorId),
    /// The server part is not base64url.
    #[error("the server id is not unpadded base64url")]
    Encoding,
    /// The server part is not an http(s) URL.
    #[error(transparent)]
    Server(#[from] InvalidServerUrl),
}

impl ConnectorPath {
    /// The app or server this path asks to connect: [`Self::key`], with a
    /// legacy product id read as its integration (`google_drive` is
    /// `google`), since only an integration is connected. Changing or
    /// removing a connection keeps the exact key the connection was listed
    /// under.
    pub(crate) fn connect_key(&self) -> Result<ConnectorKey, InvalidKey> {
        match self.kind {
            ConnectorKind::App => Ok(ConnectorKey::App(ConnectorId::from_legacy(&self.id)?)),
            ConnectorKind::Server => self.key(),
        }
    }

    /// The app or server this path names.
    pub(crate) fn key(&self) -> Result<ConnectorKey, InvalidKey> {
        match self.kind {
            ConnectorKind::App => Ok(ConnectorKey::App(ConnectorId::parse(&self.id)?)),
            ConnectorKind::Server => {
                let bytes = URL_SAFE_NO_PAD
                    .decode(&self.id)
                    .map_err(|_| InvalidKey::Encoding)?;
                let url = String::from_utf8(bytes).map_err(|_| InvalidKey::Encoding)?;
                Ok(ConnectorKey::Server(ServerUrl::parse(&url)?))
            }
        }
    }
}

/// The key string of an app or server; see the [module docs](self).
pub fn key_string(key: &ConnectorKey) -> String {
    match key {
        ConnectorKey::App(app) => format!("{}/{}", ConnectorKind::App, app.as_str()),
        ConnectorKey::Server(url) => format!(
            "{}/{}",
            ConnectorKind::Server,
            URL_SAFE_NO_PAD.encode(url.as_str())
        ),
    }
}

/// What a key names, for display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ConnectorTarget {
    /// A catalog app.
    App {
        /// Its canonical slug.
        slug: String,
    },
    /// A server added by URL.
    Server {
        /// Its normalized URL.
        url: String,
    },
}

impl From<&ConnectorKey> for ConnectorTarget {
    fn from(key: &ConnectorKey) -> Self {
        match key {
            ConnectorKey::App(app) => Self::App {
                slug: app.as_str().to_owned(),
            },
            ConnectorKey::Server(url) => Self::Server {
                url: url.as_str().to_owned(),
            },
        }
    }
}

/// What an app's import reads through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportSurface {
    /// The app's MCP tools.
    Mcp,
    /// The app's REST API.
    Api,
    /// The app's REST API through a connection that names the vendor account
    /// it reads, for an import that checks before staging that it still
    /// reads the account it planned from.
    AccountApi,
    /// The app's REST API through a connection that downloads file contents
    /// byte for byte, for an import that copies files.
    DownloadApi,
}

/// The apps Macro can import from, as the host declares them.
#[derive(Clone, Debug, Default)]
pub struct Importable {
    apps: HashMap<ConnectorId, ImportSurface>,
    /// Apps importable through another surface only for users with a feature
    /// flag on, by flag key. Elsewhere `apps` decides.
    flagged: HashMap<ConnectorId, (ImportSurface, feature_flags_core::Flag)>,
}

impl Importable {
    /// No app can be imported from.
    pub fn new() -> Self {
        Self::default()
    }

    /// `app` can be imported from through `surface`.
    pub fn with(mut self, app: ConnectorId, surface: ImportSurface) -> Self {
        self.apps.insert(app, surface);
        self
    }

    /// `app` can be imported from through `surface`, but only by users with
    /// the feature flag `flag` on: an import still being rolled out. For
    /// other users the app keeps whatever [`with`](Self::with) declared.
    pub fn with_flagged(
        mut self,
        app: ConnectorId,
        surface: ImportSurface,
        flag: feature_flags_core::Flag,
    ) -> Self {
        self.flagged.insert(app, (surface, flag));
        self
    }

    /// The flags some app's import waits on.
    pub(crate) fn flags(&self) -> impl Iterator<Item = feature_flags_core::Flag> + '_ {
        self.flagged.values().map(|(_, flag)| *flag)
    }

    /// What one user can import from: every app, and the flagged ones whose
    /// flag `enabled` says is on for them.
    pub(crate) fn for_user(&self, enabled: impl Fn(feature_flags_core::Flag) -> bool) -> Self {
        let mut apps = self.apps.clone();
        for (app, (surface, flag)) in &self.flagged {
            if enabled(*flag) {
                apps.insert(app.clone(), *surface);
            }
        }
        Self {
            apps,
            flagged: HashMap::new(),
        }
    }

    /// Whether the connector's connection provides what its import reads.
    fn available(&self, connector: &Connector) -> bool {
        let ConnectorKey::App(app) = connector.key() else {
            return false;
        };
        match self.apps.get(app) {
            Some(ImportSurface::Mcp) => connector.surfaces().mcp(),
            Some(ImportSurface::Api) => connector.surfaces().api(),
            Some(ImportSurface::AccountApi) => {
                connector.surfaces().api() && connector.surfaces().api_names_account()
            }
            Some(ImportSurface::DownloadApi) => {
                connector.surfaces().api() && connector.surfaces().api_downloads()
            }
            None => false,
        }
    }
}

/// One app or server and where the user stands with it, and who serves it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Connector)]
pub struct ConnectorResponse {
    /// The stable key, also its path under `/connectors/`.
    pub key: String,
    /// What the key names.
    pub target: ConnectorTarget,
    /// The display name.
    pub name: String,
    /// Where the user stands with it.
    pub status: ConnectorStatus,
    /// Whether the user can connect it from here.
    pub connectable: bool,
    /// Whether its connection provides MCP tools.
    pub mcp: bool,
    /// Whether its connection provides the app's REST API.
    pub api: bool,
    /// Whether Macro can import from it through its connection.
    pub import_available: bool,
    /// Set when a call was refused for a scope the connection's grant lacks:
    /// connecting it again grants that access (a step-up merged into the
    /// same grant). It stays usable meanwhile. Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    pub needs_more_access: bool,
    /// What the catalog tells the user about this connection: an outage, a
    /// nudge to reconnect, or a forced reconnect. Absent when there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub notices: Vec<ConnectorNoticeResponse>,
    /// Who serves the connection: who keeps its credentials and handles its
    /// calls. For one not connected, who connecting it would go through.
    pub source: ConnectorSource,
    /// Its icon, an absolute `https:` or `data:image/` URL; absent for a
    /// server added by URL or an app whose source has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    pub icon_url: Option<String>,
    /// Authentication method configured for a custom MCP server (non-secret
    /// metadata only; absent for catalog apps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    pub auth: Option<ServerAuthResponse>,
}

/// Non-secret authentication metadata for a custom MCP server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
#[schema(as = ServerAuth)]
pub enum ServerAuthResponse {
    /// OAuth 2.1 (or anonymous when the server requires no auth).
    #[serde(rename = "oauth")]
    OAuth,
    /// Static API key / Bearer token.
    ApiKey {
        /// Custom HTTP header name when not using `Authorization: Bearer`.
        #[serde(
            rename = "headerName",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        #[schema(required = false)]
        header_name: Option<String>,
    },
}

impl From<&ServerAuth> for ServerAuthResponse {
    fn from(auth: &ServerAuth) -> Self {
        match auth {
            ServerAuth::OAuth => Self::OAuth,
            ServerAuth::ApiKey { header_name } => Self::ApiKey {
                header_name: header_name.clone(),
            },
        }
    }
}

/// Who provides a connection, for display: Macro (anything Macro runs the
/// sign-in for: its own integrations, its built-in directory of vendors' MCP
/// servers, and Macro Connect), a third party (Nango, Pipedream, Composio),
/// which settings tells the user about, or a custom server the user added by
/// URL. Stable on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConnectorSource {
    /// Macro: its own integrations, its built-in directory and Macro Connect.
    Macro,
    /// Nango, a third party that keeps the grant and proxies calls.
    Nango,
    /// Pipedream, a third party that keeps the grant and proxies calls.
    Pipedream,
    /// Composio, a third party that keeps the grant and proxies calls.
    Composio,
    /// A server the user added by URL, reached directly. Never an app from
    /// Macro's built-in directory.
    Custom,
}

/// A provider whose wire key this API does not know: a source declared a
/// value without the API learning it, which is a bug, not a client's
/// problem.
#[derive(Debug, thiserror::Error)]
#[error("a source declares the provider key {0:?}, which the API does not know")]
pub struct UnknownProvider(pub &'static str);

impl TryFrom<Provider> for ConnectorSource {
    type Error = UnknownProvider;

    /// The provider's declared wire key, as clients receive it.
    fn try_from(provider: Provider) -> Result<Self, Self::Error> {
        match provider.key {
            "macro" => Ok(Self::Macro),
            "nango" => Ok(Self::Nango),
            "pipedream" => Ok(Self::Pipedream),
            "composio" => Ok(Self::Composio),
            "custom" => Ok(Self::Custom),
            unknown => Err(UnknownProvider(unknown)),
        }
    }
}

/// A notice on a connection. Its text never names a source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ConnectorNotice)]
pub struct ConnectorNoticeResponse {
    /// What it says.
    pub kind: ConnectorNoticeKind,
    /// The catalog's text for it; absent means the client's default text for
    /// the kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    pub message: Option<String>,
}

/// What a notice on a connection says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConnectorNoticeKind {
    /// The app is having problems: calls may fail, the connection stays
    /// usable.
    Outage,
    /// The connection works, and connecting the app again moves it to the
    /// way Macro now serves it.
    UpgradeAvailable,
    /// The connection no longer works: connect the app again.
    MustReconnect,
}

impl ConnectorNoticeResponse {
    /// The notice as a connection shows it; `None` for a kind only catalog
    /// entries carry.
    fn new(notice: &Notice) -> Option<Self> {
        let kind = match notice.kind {
            NoticeKind::Outage => ConnectorNoticeKind::Outage,
            NoticeKind::UpgradeAvailable => ConnectorNoticeKind::UpgradeAvailable,
            NoticeKind::MustReconnect => ConnectorNoticeKind::MustReconnect,
            NoticeKind::Unavailable => return None,
        };
        Some(Self {
            kind,
            message: notice.message.clone(),
        })
    }
}

impl ConnectorResponse {
    /// The connector as the web receives it; an error when its provider
    /// declares a key the API does not know.
    pub(crate) fn new(
        connector: &Connector,
        importable: &Importable,
    ) -> Result<Self, UnknownProvider> {
        Ok(Self {
            key: key_string(connector.key()),
            target: connector.key().into(),
            name: connector.name().to_owned(),
            status: connector.status().into(),
            connectable: connector.connectable(),
            mcp: connector.surfaces().mcp(),
            api: connector.surfaces().api(),
            import_available: importable.available(connector),
            needs_more_access: connector.needs_more_access(),
            notices: connector
                .notices()
                .iter()
                .filter_map(ConnectorNoticeResponse::new)
                .collect(),
            source: connector.provider().try_into()?,
            icon_url: connector.icon_url().map(str::to_owned),
            auth: connector.auth().map(Into::into),
        })
    }
}

/// What the user must do next to connect. It names the dialog the web opens,
/// never which source counts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[schema(as = ConnectStep)]
pub enum ConnectStepResponse {
    /// Open this page in a popup or browser tab. When it closes, call
    /// `POST /connectors/{kind}/{id}/complete`; it answers 404 until the
    /// connection exists, so it can be polled while the page is open.
    OpenUrl {
        /// The page.
        url: String,
    },
    /// Open the embedded connect dialog with this short-lived token. When it
    /// reports success, call `POST /connectors/{kind}/{id}/complete`.
    EmbeddedDialog {
        /// The token the dialog opens with.
        token: String,
        /// RFC 3339 expiry of the token.
        #[serde(rename = "expiresAt")]
        expires_at: String,
        /// A page that opens the same flow in a browser tab.
        link: String,
    },
    /// Open Nango's Connect UI with this short-lived connect-session token
    /// (the web: `@nangohq/frontend`; native: `link` in the system
    /// browser). When it reports a connection, or closes, call
    /// `POST /connectors/{kind}/{id}/complete`; it answers 404 until the
    /// connection exists.
    NangoConnect {
        /// The connect-session token the Connect UI opens with.
        token: String,
        /// RFC 3339 expiry of the token.
        #[serde(rename = "expiresAt")]
        expires_at: String,
        /// Nango's hosted page that opens the same flow in a browser tab.
        link: String,
    },
}

impl From<ConnectStep> for ConnectStepResponse {
    fn from(step: ConnectStep) -> Self {
        match step {
            ConnectStep::OpenUrl(url) => Self::OpenUrl { url: url.into() },
            ConnectStep::EmbeddedDialog {
                token,
                expires_at,
                link,
            } => Self::EmbeddedDialog {
                token,
                expires_at,
                link: link.into(),
            },
            ConnectStep::NangoConnect {
                token,
                expires_at,
                link,
            } => Self::NangoConnect {
                token,
                expires_at,
                link: link.into(),
            },
        }
    }
}

/// Authentication configuration supplied when adding or updating a custom MCP
/// server.
#[derive(Clone, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
#[schema(as = ServerAuthInput)]
pub enum ServerAuthInput {
    /// OAuth 2.1 (default).
    #[serde(rename = "oauth")]
    OAuth,
    /// Static API key / Bearer token.
    ApiKey {
        /// API key or bearer token (encrypted at rest, never returned).
        #[serde(rename = "apiKey")]
        api_key: String,
        /// Optional custom HTTP header name (e.g. `X-API-Key`). Omit to send
        /// `Authorization: Bearer <apiKey>`.
        #[serde(rename = "headerName", default)]
        #[schema(required = false)]
        header_name: Option<String>,
    },
}

impl ServerAuthInput {
    /// Validate into domain static-auth credentials, or `None` for OAuth.
    pub(crate) fn into_static_auth(self) -> Result<Option<StaticServerAuth>, InvalidServerAuth> {
        match self {
            Self::OAuth => Ok(None),
            Self::ApiKey {
                api_key,
                header_name,
            } => StaticServerAuth::new(&api_key, header_name.as_deref()).map(Some),
        }
    }
}

impl fmt::Debug for ServerAuthInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OAuth => formatter.write_str("OAuth"),
            Self::ApiKey { header_name, .. } => formatter
                .debug_struct("ApiKey")
                .field("header_name", header_name)
                .field("api_key", &"<redacted>")
                .finish(),
        }
    }
}

/// Adding a server by URL.
#[derive(Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddServerRequest {
    /// The server's streamable HTTP URL.
    pub url: String,
    /// Its display name; its tools are listed under it.
    pub name: String,
    /// Optional authentication mode (defaults to OAuth).
    #[serde(default)]
    #[schema(required = false)]
    pub auth: Option<ServerAuthInput>,
}

impl fmt::Debug for AddServerRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AddServerRequest")
            .field("url", &self.url)
            .field("name", &self.name)
            .field("auth", &self.auth)
            .finish()
    }
}

/// Changing a connection. Each field present is applied.
#[derive(Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConnectorRequest {
    /// Turn it on or off.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// A new display name.
    #[serde(default)]
    pub name: Option<String>,
    /// Set, rotate, or clear static API-key authentication on a custom server.
    #[serde(default)]
    #[schema(required = false)]
    pub auth: Option<ServerAuthInput>,
}

impl fmt::Debug for UpdateConnectorRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("UpdateConnectorRequest")
            .field("enabled", &self.enabled)
            .field("name", &self.name)
            .field("auth", &self.auth)
            .finish()
    }
}

/// Browsing the catalog.
#[derive(Clone, Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CatalogParams {
    /// Filter apps by name; omit to browse.
    #[serde(default)]
    pub search: Option<String>,
    /// The cursor from the previous page.
    #[serde(default)]
    pub cursor: Option<String>,
    /// Page size, 1 to 50 (default 20).
    #[serde(default)]
    pub limit: Option<u32>,
}

/// One connectable app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CatalogApp)]
pub struct CatalogAppResponse {
    /// Its connector key, `app/{slug}`.
    pub key: String,
    /// Its canonical slug.
    pub slug: String,
    /// The display name.
    pub name: String,
    /// One line on what connecting it enables.
    pub description: Option<String>,
    /// Its icon.
    pub icon_url: Option<String>,
    /// The directory's categories for it.
    pub categories: Vec<String>,
    /// The products a grant through it reaches, by display name, when it
    /// is several: the connector's Google is Drive, Docs and Sheets. Empty
    /// for an app that is one product.
    pub products: Vec<String>,
    /// What connecting it provides, where its source's catalog says; absent
    /// when it doesn't.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    pub surfaces: Option<CatalogSurfacesResponse>,
    /// Whether it can be connected now.
    pub availability: CatalogAvailability,
    /// What the catalog tells users about it: an outage (still connectable)
    /// or why it can't be connected. Absent when there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub notices: Vec<CatalogNoticeResponse>,
    /// Who connecting it would go through.
    pub source: ConnectorSource,
}

/// A notice on a catalog app. Its text never names a source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CatalogNotice)]
pub struct CatalogNoticeResponse {
    /// What it says.
    pub kind: CatalogNoticeKind,
    /// The catalog's text for it; absent means the client's default text for
    /// the kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false)]
    pub message: Option<String>,
}

/// What a notice on a catalog app says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum CatalogNoticeKind {
    /// The app is having problems: it can be connected, but calls may fail.
    Outage,
    /// It can't be connected now.
    Unavailable,
}

impl CatalogNoticeResponse {
    /// The notice as a catalog entry shows it; `None` for a kind only
    /// connections carry.
    fn new(notice: &Notice) -> Option<Self> {
        let kind = match notice.kind {
            NoticeKind::Outage => CatalogNoticeKind::Outage,
            NoticeKind::Unavailable => CatalogNoticeKind::Unavailable,
            NoticeKind::UpgradeAvailable | NoticeKind::MustReconnect => return None,
        };
        Some(Self {
            kind,
            message: notice.message.clone(),
        })
    }
}

/// What connecting a catalog app provides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CatalogSurfaces)]
pub struct CatalogSurfacesResponse {
    /// MCP tools agents call.
    pub mcp: bool,
    /// The app's REST API.
    pub api: bool,
}

/// Whether a catalog app can be connected now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum CatalogAvailability {
    /// It can be connected, maybe with an outage notice.
    Available,
    /// Listed, but it can't be connected: nothing takes new connections to
    /// it. Its notices say why.
    Unavailable,
}

impl From<Availability> for CatalogAvailability {
    fn from(availability: Availability) -> Self {
        match availability {
            Availability::Available => Self::Available,
            Availability::Unavailable => Self::Unavailable,
        }
    }
}

impl TryFrom<CatalogApp> for CatalogAppResponse {
    type Error = UnknownProvider;

    fn try_from(app: CatalogApp) -> Result<Self, Self::Error> {
        Ok(Self {
            key: key_string(&ConnectorKey::App(app.id.clone())),
            slug: app.id.as_str().to_owned(),
            name: app.name,
            description: app.description,
            icon_url: app.icon_url,
            categories: app.categories,
            products: app.products,
            surfaces: app.surfaces.map(|surfaces| CatalogSurfacesResponse {
                mcp: surfaces.mcp(),
                api: surfaces.api(),
            }),
            availability: app.availability.into(),
            notices: app
                .notices
                .iter()
                .filter_map(CatalogNoticeResponse::new)
                .collect(),
            source: app.provider.try_into()?,
        })
    }
}

/// A page of the catalog, most popular first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CatalogPage)]
pub struct CatalogPageResponse {
    /// The apps, in display order.
    pub apps: Vec<CatalogAppResponse>,
    /// The cursor for the next page; absent on the last.
    pub next_cursor: Option<String>,
    /// Whether some apps are left out because part of the catalog can't be
    /// read right now; browsing again later may list them.
    pub incomplete: bool,
}

/// What removing a connection did at the vendor. Removing Macro's
/// connection never revokes access by itself; this says whether the vendor
/// did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = VendorRevoke)]
pub enum VendorRevokeResponse {
    /// The vendor ended the grant.
    Revoked,
    /// Nothing could be sent: the vendor may still list access.
    NotRevocable,
    /// The vendor refused or couldn't be reached: it may still list access.
    Failed,
}

impl From<integrations_core::models::VendorRevocation> for VendorRevokeResponse {
    fn from(revocation: integrations_core::models::VendorRevocation) -> Self {
        use integrations_core::models::VendorRevocation;
        match revocation {
            VendorRevocation::Revoked => Self::Revoked,
            VendorRevocation::NotRevocable => Self::NotRevocable,
            VendorRevocation::Failed => Self::Failed,
        }
    }
}

/// An app the user connected through a setup Macro no longer runs, to
/// connect again; it never says which source held it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PreviousApp)]
pub struct PreviousAppResponse {
    /// The integration to connect (`google` for Google Drive), keyed
    /// `app/{slug}` as a connector.
    pub slug: String,
    /// What users call it.
    pub name: String,
    /// Its icon, if any.
    pub icon_url: Option<String>,
    /// Whether connecting it goes anywhere now; false when Macro no longer
    /// offers the app.
    pub connectable: bool,
}

impl From<integrations_core::models::PreviousApp> for PreviousAppResponse {
    fn from(app: integrations_core::models::PreviousApp) -> Self {
        Self {
            slug: app.app.as_str().to_owned(),
            name: app.name,
            icon_url: app.icon_url,
            connectable: app.connectable,
        }
    }
}

/// A removed connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = RemovedConnector)]
pub struct RemovedResponse {
    /// What happened at the vendor, where its source can tell.
    pub vendor_revoke: Option<VendorRevokeResponse>,
}

/// Where the connector sent the browser back after a connect, as the web
/// app's callback page received it (RFC 6749 §4.1.2, RFC 9207).
#[derive(Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = FinishConnectRequest)]
pub struct FinishConnectRequest {
    /// The flow's `state`.
    pub state: String,
    /// The authorization code, on success.
    #[serde(default)]
    pub code: Option<String>,
    /// The issuer that answered (`iss`).
    #[serde(default)]
    pub iss: Option<String>,
    /// The error code, on failure.
    #[serde(default)]
    pub error: Option<String>,
}

impl std::fmt::Debug for FinishConnectRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FinishConnectRequest")
            .field("iss", &self.iss)
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl From<FinishConnectRequest> for integrations_core::models::ConnectRedirect {
    fn from(request: FinishConnectRequest) -> Self {
        Self {
            state: request.state,
            code: request.code,
            iss: request.iss,
            error: request.error,
        }
    }
}

/// What a failed connect means for the user, for clients that branch on it.
/// A provider outage is an `UpstreamErrorResponse` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectErrorCode {
    /// The connection service refused how Macro asked it to connect; nothing
    /// the user does fixes it.
    ConnectMisconfigured,
    /// The user's consent was declined, expired or no longer works: connect
    /// again.
    ReconnectRequired,
    /// The custom MCP server does not support OAuth discovery or registration
    /// (for example, it requires a static API key).
    #[serde(rename = "oauth_not_supported")]
    OAuthNotSupported,
}

/// The body of a connect that failed for a reason the client can explain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ConnectErrorResponse {
    /// What went wrong, in plain words.
    pub message: String,
    /// What it means for the user.
    pub code: ConnectErrorCode,
}
