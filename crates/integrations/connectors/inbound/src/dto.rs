//! What the `/connectors` API sends and receives.
//!
//! # The connector key
//!
//! Every app and server has one stable, URL-safe key string, `{kind}/{id}`,
//! which is also its path under `/connectors/`:
//!
//! - an app: `app/{slug}`, the app's canonical slug (`app/linear`; an alias
//!   such as `slack_v2` folds to `app/slack`);
//! - a server added by URL: `server/{id}`, where `id` is the server's
//!   normalized URL in unpadded base64url (RFC 4648 §5), so it never needs
//!   escaping (`https://mcp.example.com/mcp` is
//!   `server/aHR0cHM6Ly9tY3AuZXhhbXBsZS5jb20vbWNw`).
//!
//! Clients use the key as given and never build one, except
//! `app/{slug}` from a catalog entry's slug.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use connectors_core::discovery::CatalogApp;
use connectors_core::models::{
    ConnectStep, ConnectSurface, Connector, ConnectorId, ConnectorKey, InvalidConnectorId,
    InvalidServerUrl, Revocation, ServerUrl,
};
pub use connectors_core::tools::ConnectorStatus;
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
    flagged: HashMap<ConnectorId, (ImportSurface, &'static str)>,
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
        flag: &'static str,
    ) -> Self {
        self.flagged.insert(app, (surface, flag));
        self
    }

    /// The flags some app's import waits on.
    pub(crate) fn flags(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.flagged.values().map(|(_, flag)| *flag)
    }

    /// What one user can import from: every app, and the flagged ones whose
    /// flag `enabled` says is on for them.
    pub(crate) fn for_user(&self, enabled: impl Fn(&str) -> bool) -> Self {
        let mut apps = self.apps.clone();
        for (app, (surface, flag)) in &self.flagged {
            if enabled(flag) {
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

    /// The surface `app`'s import reads, if Macro imports from it.
    pub(crate) fn reads(&self, app: &ConnectorId) -> Option<ConnectSurface> {
        match self.apps.get(app)? {
            ImportSurface::Mcp => Some(ConnectSurface::Mcp),
            ImportSurface::Api | ImportSurface::AccountApi | ImportSurface::DownloadApi => {
                Some(ConnectSurface::Api)
            }
        }
    }

    /// Whether connecting the app for its API (`surface: api`) would let
    /// Macro import from it: its import reads the REST API, and its
    /// connection (through the MCP provider) lacks one that connecting adds.
    fn connectable(&self, connector: &Connector) -> bool {
        let ConnectorKey::App(app) = connector.key() else {
            return false;
        };
        self.reads(app) == Some(ConnectSurface::Api) && connector.api_by_connecting()
    }
}

/// One app or server and where the user stands with it. It never says
/// which provider holds the connection.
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
    /// Whether connecting it again for its import (`surface: import` on
    /// connect) would let Macro import from it: its connection lacks the
    /// REST API the import reads.
    pub import_connectable: bool,
    /// The vendor account its connection is signed in to (an email or
    /// workspace), when known: which account, never which provider.
    pub account_label: Option<String>,
}

impl ConnectorResponse {
    /// The connector as the web receives it.
    pub(crate) fn new(connector: &Connector, importable: &Importable) -> Self {
        Self {
            key: key_string(connector.key()),
            target: connector.key().into(),
            name: connector.name().to_owned(),
            status: connector.status().into(),
            connectable: connector.connectable(),
            mcp: connector.surfaces().mcp(),
            api: connector.surfaces().api(),
            import_available: importable.available(connector),
            import_connectable: importable.connectable(connector),
            account_label: connector.account_label().map(str::to_owned),
        }
    }
}

/// What removing a connection did to its grant at the app: deleting Macro's
/// copy never revokes it on its own, so the user is told which.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum RevocationResponse {
    /// The app ended the grant.
    Revoked,
    /// Macro can't revoke it: it stays alive at the app until the user
    /// revokes it in the app's settings.
    NotRevocable,
    /// The app refused the revoke or couldn't be reached: the grant may
    /// still be alive there.
    Failed,
}

impl From<Revocation> for RevocationResponse {
    fn from(revocation: Revocation) -> Self {
        match revocation {
            Revocation::Revoked => Self::Revoked,
            Revocation::NotRevocable => Self::NotRevocable,
            Revocation::Failed => Self::Failed,
        }
    }
}

/// A removed connection, and what became of its grant at the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = RemovedConnector)]
pub struct RemovedConnectorResponse {
    /// What became of its grant at the app.
    pub revocation: RevocationResponse,
}

/// What the user must do next to connect. It never says whose flow it is.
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
}

impl From<ConnectStep> for ConnectStepResponse {
    fn from(step: ConnectStep) -> Self {
        match step {
            ConnectStep::OpenUrl(url) => Self::OpenUrl { url: url.into() },
        }
    }
}

/// Adding a server by URL.
#[derive(Clone, Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddServerRequest {
    /// The server's streamable HTTP URL.
    pub url: String,
    /// Its display name; its tools are listed under it.
    pub name: String,
}

/// Beginning a connect. Every field is optional, and so is the body.
#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StartConnectRequest {
    /// What the connection is for, where an app has two ways to connect
    /// (its MCP tools and its REST API). Without it, the app's default.
    #[serde(default)]
    pub surface: Option<StartConnectSurface>,
}

impl StartConnectRequest {
    /// The request a connect's body carries. An empty body is the default:
    /// the web marks every POST as JSON, a bodiless one too.
    pub(crate) fn from_body(body: &[u8]) -> Result<Self, serde_json::Error> {
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(Self::default());
        }
        serde_json::from_slice(body)
    }
}

/// What a connect is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ConnectSurface)]
pub enum StartConnectSurface {
    /// The app's MCP tools.
    Mcp,
    /// The app's REST API.
    Api,
    /// The app's import: whichever surface Macro's importer for the app
    /// reads (the API for Notion), else the app's default.
    Import,
}

impl StartConnectSurface {
    /// The surface to connect, for a user who can import from `importable`.
    pub(crate) fn resolve(
        self,
        key: &ConnectorKey,
        importable: &Importable,
    ) -> Option<ConnectSurface> {
        match self {
            Self::Mcp => Some(ConnectSurface::Mcp),
            Self::Api => Some(ConnectSurface::Api),
            Self::Import => match key {
                ConnectorKey::App(app) => importable.reads(app),
                ConnectorKey::Server(_) => None,
            },
        }
    }
}

/// Changing a connection. Each field present is applied.
#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConnectorRequest {
    /// Turn it on or off.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// A new display name.
    #[serde(default)]
    pub name: Option<String>,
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
}

impl From<CatalogApp> for CatalogAppResponse {
    fn from(app: CatalogApp) -> Self {
        Self {
            key: key_string(&ConnectorKey::App(app.id.clone())),
            slug: app.id.as_str().to_owned(),
            name: app.name,
            description: app.description,
            icon_url: app.icon_url,
            categories: app.categories,
        }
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
}
