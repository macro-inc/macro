#![deny(missing_docs)]
//! The native source: Macro's own integrations. Two kinds of connection, one
//! source (`native`, provider Macro):
//!
//! - **The GitHub account link.** A user who linked GitHub to their Macro
//!   account has GitHub connected, through GitHub's own MCP server. The link
//!   and that server use the same GitHub App, so the link's token is a valid
//!   bearer there and the user never authorizes GitHub twice. The token
//!   lives with the link in the authentication service and is never stored
//!   here. A link whose token GitHub no longer accepts is held but not
//!   authorized: the resolver reports it as needing reauthorization
//!   (rule 8). Removing the connection unlinks the account. The enabled
//!   toggle and display name stay where they always were: a row in
//!   `mcp_servers` at GitHub's address, whose credentials are never read.
//! - **The built-in vendor MCP servers** (`mcp_overlays`: Linear, Notion's
//!   MCP, ...): Macro's built-in directory. Signing in registers Macro's
//!   OAuth client with the vendor's server (dynamic registration) and stores
//!   the grant in the user's `mcp_servers` row at that address; the row is
//!   listed as the apps at that address.
//!
//! The custom source reads the same table and leaves out every row this one
//! lists (`Overlays::is_built_in`), so no row is listed by both.

use integrations_core::models::{
    ConnectStep, ConnectingFor, ConnectorId, ConnectorKey, ServerUrl, Upstream,
};
use integrations_core::ports::{GrantState, SourceRefusal};
use integrations_core::served::{ConnectionRef, ServedBy};
use integrations_core::serving::{EndpointName, SourceApp, SourceAppId};
use integrations_core::source::{
    ApiTraits, ConnectRequest, ConnectTarget, ConnectionChange, Dialed, Finish, Finished,
    McpConnection, Provider, Removal, RemoveMode, Source, SourceConnection, SourceId, SourceInfo,
    UserId,
};
use integrations_outbound::app_metadata::ShippedMetadata;
use integrations_outbound::guarded_http::McpHttp;
use integrations_outbound::icons;
use integrations_outbound::mcp_servers::models::{
    GITHUB_MCP_SERVER_URL, MacroUserIdStr, McpServer, McpServerRecord, dial_with_bearer, is_github,
};
use integrations_outbound::mcp_servers::server_rows::ServerRows;
use integrations_outbound::mcp_servers::store::{McpServerStore, OAuthClient};
use integrations_outbound::overlays::{OverlayCatalog, Overlays};
use rootcause::Report;
use rootcause::compat::IntoRootcause as _;
use std::sync::Arc;
use url::Url;
use uuid::Uuid;

/// The link as the authentication service keeps it.
pub mod auth_service;

#[cfg(test)]
mod test;

/// The name GitHub goes by until the user renames it.
const GITHUB_NAME: &str = "GitHub";

/// The web page that starts linking GitHub to the user's Macro account,
/// under the app's origin. Connecting GitHub through this source opens it,
/// so the web opens what the server answers for every app, GitHub included.
const LINK_PAGE_PATH: &str = "/app/connect/github";

/// Where a user's GitHub account link stands. Both linked states name the
/// link, which unlinking it names in turn.
#[derive(Clone, PartialEq, Eq)]
pub enum LinkToken {
    /// Linked, with a token GitHub still accepts.
    Working {
        /// The link, which unlinking names.
        link_id: Uuid,
        /// The link's GitHub token.
        token: String,
    },
    /// Linked, but GitHub no longer accepts the token.
    NeedsReauth {
        /// The link, which unlinking names.
        link_id: Uuid,
    },
    /// Never linked, or unlinked since.
    NotLinked,
}

impl LinkToken {
    /// The link, unless there is none.
    fn link_id(&self) -> Option<Uuid> {
        match self {
            Self::Working { link_id, .. } | Self::NeedsReauth { link_id } => Some(*link_id),
            Self::NotLinked => None,
        }
    }
}

impl std::fmt::Debug for LinkToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Working { link_id, .. } => {
                write!(
                    formatter,
                    "Working {{ link_id: {link_id}, token: [REDACTED] }}"
                )
            }
            Self::NeedsReauth { link_id } => {
                write!(formatter, "NeedsReauth {{ link_id: {link_id} }}")
            }
            Self::NotLinked => formatter.write_str("NotLinked"),
        }
    }
}

/// The account link, owned by the authentication service.
///
/// Object-safe (`async_trait`) so the source holds it as `Arc<dyn _>` and
/// tests swap in a fake.
#[async_trait::async_trait]
pub trait GithubAccountLink: Send + Sync {
    /// Where the user's link stands, with its token when it works.
    async fn token(&self, user: &MacroUserIdStr<'static>) -> Result<LinkToken, Report>;

    /// Unlink the user's GitHub account while its link is still `link_id`.
    /// Succeeds without unlinking when there is no link or the user linked
    /// again since, so a retry never removes the new link.
    async fn unlink(&self, user: &MacroUserIdStr<'static>, link_id: Uuid) -> Result<(), Report>;
}

/// The native source's `sources.id`.
pub const ID: SourceId = SourceId::new("native");

/// What users are told provides a native connection: Macro itself.
const PROVIDER: Provider = Provider {
    key: "macro",
    name: "Macro",
    third_party: false,
};

/// GitHub's slug, the app the account link connects.
const GITHUB_SLUG: &str = "github";

/// Macro's own integrations: GitHub by the account link, and the built-in
/// vendor MCP servers by the user's rows at their addresses.
pub struct NativeSource<S, O> {
    link: Arc<dyn GithubAccountLink>,
    rows: ServerRows<S, O>,
    /// The built-in directory: the vendor servers by app slug.
    overlays: Arc<dyn OverlayCatalog>,
    /// Their display metadata, and GitHub's.
    shipped: Arc<ShippedMetadata>,
    server: Url,
    link_page: Url,
}

impl<S, O> NativeSource<S, O>
where
    S: McpServerStore,
    O: OAuthClient,
    anyhow::Error: From<S::Err>,
{
    /// A source over `link` and the `mcp_servers` rows in `store` (each
    /// user's GitHub toggle, and their rows at the built-in addresses of
    /// `overlays`), signing in to vendor servers through `oauth` and dialing
    /// through `http`, listing its apps under the names and icons of
    /// `shipped`. A user links GitHub on the app's link page, at
    /// `app_origin`.
    pub fn new(
        link: Arc<dyn GithubAccountLink>,
        store: Arc<S>,
        oauth: Arc<O>,
        http: McpHttp,
        overlays: Arc<dyn OverlayCatalog>,
        shipped: Arc<ShippedMetadata>,
        app_origin: &Url,
    ) -> Result<Self, Report> {
        Ok(Self {
            link,
            rows: ServerRows::new(ID, store, oauth, http),
            overlays,
            shipped,
            server: Url::parse(GITHUB_MCP_SERVER_URL)?,
            link_page: app_origin.join(LINK_PAGE_PATH)?,
        })
    }

    /// Dial `server` instead of GitHub's, for tests.
    #[cfg(test)]
    fn with_server(mut self, server: Url) -> Self {
        self.server = server;
        self
    }

    /// `app` as this source lists it: MCP only (neither the link nor a
    /// vendor server provides an API), with its shipped display data: the
    /// vendor's icon resolved into `native_apps.json`, else a monogram.
    fn source_app(&self, app: &ConnectorId) -> SourceApp {
        let shipped = self.shipped.app(app);
        let icon = icons::vendor_or_monogram(shipped.icon_url.as_deref(), &shipped.name);
        SourceApp::new(SourceAppId::from(app), [EndpointName::mcp()], icon)
            .named(Some(shipped.name))
            .described(shipped.description, shipped.categories)
    }

    /// The user's toggle row at GitHub's address, in whichever spelling it
    /// was stored.
    async fn toggle(&self, user: &UserId) -> Result<Option<McpServerRecord>, Report> {
        let rows = self
            .rows
            .store()
            .list(user)
            .await
            .map_err(|error| anyhow::Error::from(error).into_rootcause())?;
        Ok(rows
            .into_iter()
            .find(|record| ServerUrl::parse(&record.url).is_ok_and(|url| is_github(&url))))
    }

    /// The user's link as a connection, or `None` when they never linked.
    async fn link_connection(
        &self,
        user: &UserId,
    ) -> Result<Option<SourceConnection<McpServer>>, Report> {
        let token = match self.link.token(user).await? {
            LinkToken::NotLinked => return Ok(None),
            LinkToken::NeedsReauth { .. } => None,
            LinkToken::Working { token, .. } => Some(token),
        };
        let toggle = self.toggle(user).await?;
        let key = github_key();
        // The account link has no id of its own: it is known by its owner and
        // GitHub's server, as its toggle row is.
        let id = ConnectionRef::of_user_server(user, self.server.as_str());

        Ok(Some(SourceConnection {
            integration: None,
            id: id.clone(),
            key: key.clone(),
            apps: vec![github_app()],
            name: toggle
                .as_ref()
                .map_or_else(|| GITHUB_NAME.to_owned(), |row| row.server_name.clone()),
            icon: None,
            enabled: toggle.as_ref().is_none_or(|row| row.enabled),
            grant: if token.is_some() {
                GrantState::Working
            } else {
                GrantState::Dead
            },
            auth: None,
            mcp: Some(Arc::new(GithubMcp {
                key,
                by: ServedBy::new(ID, github_app(), id),
                server: self.server.clone(),
                token,
                http: self.rows.http().clone(),
            })),
            api: None,
        }))
    }

    /// The user's rows at a built-in address, each as the apps there.
    async fn vendor_connections(
        &self,
        user: &UserId,
        overlays: &Overlays,
    ) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        Ok(self
            .rows
            .rows(user)
            .await?
            .into_iter()
            .filter(|(url, _)| overlays.is_built_in(url))
            .map(|(url, record)| {
                let apps = vendor_apps(overlays, &url);
                self.rows.connection(url, record, apps)
            })
            .collect())
    }

    /// The vendor server `app` is at, unless it has none (or is GitHub,
    /// which the link connects).
    fn vendor_server<'o>(overlays: &'o Overlays, app: &ConnectorId) -> Option<&'o ServerUrl> {
        overlays
            .server_of(app)
            .filter(|_| app.as_str() != GITHUB_SLUG)
    }

    /// What `key` names here.
    async fn held(&self, key: &ConnectorKey) -> Result<Held, Report> {
        match key {
            ConnectorKey::App(app) if app.as_str() == GITHUB_SLUG => Ok(Held::Link),
            ConnectorKey::Server(url) if !is_github(url) => {
                let overlays = self.overlays.overlays().await?;
                if overlays.is_built_in(url) {
                    Ok(Held::Vendor(url.clone()))
                } else {
                    Err(SourceRefusal::Unsupported(key.clone()).into())
                }
            }
            _ => Err(SourceRefusal::Unsupported(key.clone()).into()),
        }
    }

    /// Change the toggle row of a user who holds the link.
    async fn update_toggle(
        &self,
        user: &UserId,
        update: impl FnOnce(&mut McpServerRecord),
    ) -> Result<(), Report> {
        if self.link.token(user).await? == LinkToken::NotLinked {
            return Err(SourceRefusal::NotFound(github_key()).into());
        }

        let mut row = self.toggle(user).await?.unwrap_or_else(|| McpServerRecord {
            icon_url: None,
            user_id: user.clone(),
            url: GITHUB_MCP_SERVER_URL.to_owned(),
            server_name: GITHUB_NAME.to_owned(),
            credentials: None,
            static_auth: None,
            enabled: true,
        });
        update(&mut row);
        // The token lives with the link; the row never holds one.
        row.credentials = None;
        row.static_auth = None;
        self.rows
            .store()
            .save(&row)
            .await
            .map_err(|error| anyhow::Error::from(error).into_rootcause())
    }

    /// Coming back from the link page answers the new link, or `None`
    /// while there is none yet: the web polls this while the page is open,
    /// so not yet is an answer, not an error.
    async fn returned_from_link(&self, user: &UserId) -> Result<Option<Finished>, Report> {
        Ok(self
            .link_connection(user)
            .await?
            .map(|connection| Finished {
                user: user.clone(),
                key: connection.key,
            }))
    }
}

/// What a key names in the native source.
enum Held {
    /// GitHub, by the account link.
    Link,
    /// The user's row at this built-in address.
    Vendor(ServerUrl),
}

#[async_trait::async_trait]
impl<S, O> Source<McpServer> for NativeSource<S, O>
where
    S: McpServerStore,
    O: OAuthClient,
    anyhow::Error: From<S::Err>,
{
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: ID,
            provider: PROVIDER,
            api: ApiTraits::default(),
        }
    }

    /// GitHub and every built-in vendor server's app, MCP only, with their
    /// shipped name, icon, description and categories.
    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        let overlays = self.overlays.overlays().await?;
        let github = github();
        let mut apps: Vec<SourceApp> = std::iter::once(&github)
            .chain(overlays.apps().filter(|app| **app != github))
            .map(|app| self.source_app(app))
            .collect();
        apps.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(apps)
    }

    #[tracing::instrument(name = "native.connections", skip_all, fields(connections = tracing::field::Empty), err)]
    async fn connections(&self, user: &UserId) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        let (link, overlays) = futures::join!(self.link_connection(user), self.overlays.overlays());
        let overlays = overlays?;
        let mut connections: Vec<_> = link?.into_iter().collect();
        connections.extend(self.vendor_connections(user, &overlays).await?);
        tracing::Span::current().record("connections", connections.len());
        Ok(connections)
    }

    /// GitHub opens the app's own link page, never GitHub's consent URL:
    /// that URL signs whoever finishes it in to the account, so it is only
    /// minted by the page, in the signed-in user's browser. For the same
    /// reason a managed account can't be linked from here. A built-in
    /// vendor app (or its address) signs in to the vendor's server through
    /// its OAuth authorization server; that needs no browser session of the
    /// account it is for, so a managed account may be connected.
    #[tracing::instrument(name = "native.connect", skip_all, err)]
    async fn connect(&self, request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        let url = match request.target {
            ConnectTarget::App(app) if app.as_str() == GITHUB_SLUG => {
                if request.connecting == ConnectingFor::ManagedAccount {
                    return Err(SourceRefusal::SignedInAccountOnly.into());
                }
                return Ok(ConnectStep::OpenUrl(self.link_page.clone()));
            }
            ConnectTarget::App(app) => {
                let slug = ConnectorId::parse(app.as_str()).map_err(Report::new)?;
                let overlays = self.overlays.overlays().await?;
                Self::vendor_server(&overlays, &slug)
                    .cloned()
                    .ok_or(SourceRefusal::Unsupported(ConnectorKey::App(slug)))?
            }
            ConnectTarget::Server(url) => {
                let key = ConnectorKey::Server(url.clone());
                let Held::Vendor(url) = self.held(&key).await? else {
                    return Err(SourceRefusal::Unsupported(key).into());
                };
                url
            }
        };
        self.rows.sign_in(request.user, &url).await
    }

    /// A vendor server's sign-in finishes on its OAuth redirect, which this
    /// source redeems when the flow is to a built-in address. Coming back
    /// from the GitHub link page answers the new link; coming back from a
    /// vendor sign-in answers the row its redirect stored, once that holds
    /// a grant.
    #[tracing::instrument(name = "native.finish", skip_all, err)]
    async fn finish(&self, finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        match finish {
            Finish::Redirect {
                redirect,
                may_finish,
            } => {
                let overlays = self.overlays.overlays().await?;
                self.rows
                    .finish_redirect(redirect, may_finish, |url| {
                        overlays.is_built_in(url) && !is_github(url)
                    })
                    .await
            }
            Finish::Returned { user, app } if app.as_str() == GITHUB_SLUG => {
                self.returned_from_link(user).await
            }
            Finish::Returned { user, app } => {
                let Ok(slug) = ConnectorId::parse(app.as_str()) else {
                    return Ok(None);
                };
                let overlays = self.overlays.overlays().await?;
                let Some(url) = Self::vendor_server(&overlays, &slug) else {
                    return Ok(None);
                };
                Ok(self.rows.signed_in(user, url).await?.then(|| Finished {
                    user: user.clone(),
                    key: ConnectorKey::Server(url.clone()),
                }))
            }
        }
    }

    #[tracing::instrument(name = "native.update", skip(self, user, change), err)]
    async fn update(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        change: &ConnectionChange,
    ) -> Result<(), Report> {
        if matches!(change, ConnectionChange::StaticAuth(_)) {
            return Err(SourceRefusal::Unsupported(key.clone()).into());
        }
        match self.held(key).await? {
            Held::Vendor(url) => self.rows.update(user, &url, change).await,
            Held::Link => match change {
                ConnectionChange::Enabled(enabled) => {
                    self.update_toggle(user, |row| row.enabled = *enabled).await
                }
                ConnectionChange::Name(name) => {
                    let name = name.trim();
                    if name.is_empty() {
                        return Err(SourceRefusal::EmptyName.into());
                    }
                    self.update_toggle(user, |row| name.clone_into(&mut row.server_name))
                        .await
                }
                ConnectionChange::StaticAuth(_) => {
                    Err(SourceRefusal::Unsupported(key.clone()).into())
                }
            },
        }
    }

    /// GitHub: unlink the account, then forget the toggle so a later link
    /// starts enabled under GitHub's own name. Unlinking fails when the
    /// authentication service's unlink does, in either mode, so nothing
    /// stays linked behind a success. A vendor server: delete the row and
    /// the grant it holds, in either mode (the grant lives only in the row,
    /// with no provider to revoke it at); removing one the user does not
    /// hold succeeds.
    #[tracing::instrument(name = "native.remove", skip(self, user), err)]
    async fn remove(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        _mode: RemoveMode,
    ) -> Result<Removal, Report> {
        if let Held::Vendor(url) = self.held(key).await? {
            return self.rows.remove(user, &url).await;
        }
        if let Some(link_id) = self.link.token(user).await?.link_id() {
            self.link.unlink(user, link_id).await?;
        }
        if let Some(row) = self.toggle(user).await? {
            self.rows
                .store()
                .delete(user, &row.url)
                .await
                .map_err(|error| anyhow::Error::from(error).into_rootcause())?;
        }
        Ok(Removal { revocation: None })
    }
}

/// GitHub's MCP server with the link's token.
struct GithubMcp {
    key: ConnectorKey,
    /// The link, as audited.
    by: ServedBy,
    server: Url,
    /// `None` when GitHub no longer accepts the link's token.
    token: Option<String>,
    http: McpHttp,
}

impl GithubMcp {
    fn token(&self) -> Result<&str, Report> {
        self.token
            .as_deref()
            .ok_or_else(|| SourceRefusal::NeedsReauth(self.key.clone()).into())
    }
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for GithubMcp {
    async fn dial(&self) -> Result<Vec<Dialed<McpServer>>, Report> {
        let token = self.token()?;
        let server = dial_with_bearer(&self.http, &self.server, token)
            .await
            .into_rootcause()?;
        Ok(vec![Dialed {
            server: None,
            session: self.by.clone().serve(server),
        }])
    }

    async fn upstream(&self) -> Result<Upstream, Report> {
        let token = self.token()?;
        Ok(Upstream::new(
            self.server.clone(),
            Some(token.to_owned()),
            http::HeaderMap::new(),
            self.by.clone(),
        ))
    }
}

/// GitHub's id.
fn github() -> ConnectorId {
    ConnectorId::parse(GITHUB_SLUG).expect("`github` is an app slug")
}

/// GitHub's key: the source's handle for the link.
fn github_key() -> ConnectorKey {
    ConnectorKey::App(github())
}

/// GitHub's source app here.
fn github_app() -> SourceAppId {
    SourceAppId::from(&github())
}

/// The apps of the built-in vendor server at `url`, GitHub left out (the
/// link connects it).
fn vendor_apps(overlays: &Overlays, url: &ServerUrl) -> Vec<SourceAppId> {
    overlays
        .apps_at(url)
        .filter(|app| app.as_str() != GITHUB_SLUG)
        .map(SourceAppId::from)
        .collect()
}
