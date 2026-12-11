//! The custom source: the `mcp_servers` rows a user added by URL, signed in
//! to with Macro's own OAuth client and dialed in process.
//!
//! It has no catalog ([`Source::apps`] is empty): every row is a server,
//! keyed by its address, to no app. Rows at an address in Macro's built-in
//! directory (`mcp_overlays`) are the native source's, listed as that app,
//! and GitHub's row stores the account link's toggle; both are left out
//! here, so no row is ever listed by both sources.

use crate::server_directory::{self, AddServerError, ServerDirectory};
use crate::server_icon::server_icon;
use integrations_core::models::{
    AddedBy, ConnectStep, ConnectorId, ConnectorKey, InvalidServerAuth, ServerUrl, StaticServerAuth,
};
use integrations_core::ports::SourceRefusal;
use integrations_core::serving::{SourceApp, SourceAppId};
use integrations_core::source::{
    ApiTraits, ConnectRequest, ConnectTarget, ConnectionChange, Finish, Finished, Provider,
    Removal, RemoveMode, Source, SourceConnection, SourceId, SourceInfo, UserId,
};
use integrations_outbound::guarded_http::McpHttp;
use integrations_outbound::mcp_servers::models::{McpServer, McpServerRecord};
use integrations_outbound::mcp_servers::server_rows::ServerRows;
use integrations_outbound::mcp_servers::store::{McpServerStore, OAuthClient};
use integrations_outbound::overlays::{OverlayCatalog, Overlays};
use rootcause::Report;
use rootcause::compat::IntoRootcause as _;
use std::sync::Arc;

#[cfg(test)]
mod table_test;
#[cfg(test)]
mod test;

/// The custom source's `sources.id`.
pub const ID: SourceId = SourceId::new("custom");

/// What users are told provides a custom connection: a server they added
/// themselves, signed in to directly, no third party between.
const PROVIDER: Provider = Provider {
    key: "custom",
    name: "Custom",
    third_party: false,
};

/// The servers users add by URL.
pub struct CustomSource<S, O> {
    rows: ServerRows<S, O>,
    /// Macro's built-in directory: the addresses whose rows are not ours.
    overlays: Arc<dyn OverlayCatalog>,
}

impl<S, O> CustomSource<S, O>
where
    S: McpServerStore,
    O: OAuthClient,
    anyhow::Error: From<S::Err>,
{
    /// A source over the `mcp_servers` rows in `store` outside the built-in
    /// directory of `overlays`, signing in through `oauth` and dialing
    /// through `http`.
    pub fn new(
        store: Arc<S>,
        oauth: Arc<O>,
        http: McpHttp,
        overlays: Arc<dyn OverlayCatalog>,
    ) -> Self {
        Self {
            rows: ServerRows::new(ID, store, oauth, http),
            overlays,
        }
    }

    /// The user's rows outside the built-in directory.
    async fn own_rows(
        &self,
        user: &UserId,
        overlays: &Overlays,
    ) -> Result<Vec<(ServerUrl, McpServerRecord)>, Report> {
        Ok(self
            .rows
            .rows(user)
            .await?
            .into_iter()
            .filter(|(url, _)| !overlays.is_built_in(url))
            .collect())
    }

    /// `key` as one of this source's addresses: a server's address outside
    /// the built-in directory. `None` for a built-in address (the native
    /// source's); an app is refused.
    async fn own_address<'k>(
        &self,
        key: &'k ConnectorKey,
    ) -> Result<Option<&'k ServerUrl>, Report> {
        let ConnectorKey::Server(url) = key else {
            return Err(SourceRefusal::Unsupported(key.clone()).into());
        };
        let overlays = self.overlays.overlays().await?;
        Ok((!overlays.is_built_in(url)).then_some(url))
    }

    /// The row at `url` as this source's connection: a server, to no app,
    /// with its own icon.
    fn connection(&self, url: ServerUrl, record: McpServerRecord) -> SourceConnection<McpServer> {
        let icon = server_icon(&url, &record);
        let mut connection = self.rows.connection(url, record, Vec::new());
        connection.icon = Some(icon);
        connection
    }

    /// The row at `url` as answered when adding it: a server with its own
    /// icon, or, at a built-in address, the row of the apps there (which
    /// show their apps' icons).
    fn added(
        &self,
        url: &ServerUrl,
        record: McpServerRecord,
        apps: Vec<SourceAppId>,
    ) -> SourceConnection<McpServer> {
        match apps.is_empty() {
            true => self.connection(url.clone(), record),
            false => self.rows.connection(url.clone(), record, apps),
        }
    }
}

#[async_trait::async_trait]
impl<S, O> Source<McpServer> for CustomSource<S, O>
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

    /// None: a server added by URL is to no app. The built-in vendor servers
    /// are the native source's catalog.
    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        Ok(Vec::new())
    }

    #[tracing::instrument(name = "custom.connections", skip_all, fields(connections = tracing::field::Empty), err)]
    async fn connections(&self, user: &UserId) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        let overlays = self.overlays.overlays().await?;
        let connections: Vec<_> = self
            .own_rows(user, &overlays)
            .await?
            .into_iter()
            .map(|(url, record)| self.connection(url, record))
            .collect();
        tracing::Span::current().record("connections", connections.len());
        Ok(connections)
    }

    /// Sign in to a server by URL through its OAuth authorization server.
    /// The row need not exist yet: redeeming the redirect stores it. A
    /// built-in address may be signed in to from here too (a user typed it
    /// in); its redirect is the native source's to redeem, and the row then
    /// lists as that app. A server needs no browser session of the account
    /// it is for, so a managed account may be connected too.
    #[tracing::instrument(name = "custom.connect", skip_all, err)]
    async fn connect(&self, request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        match request.target {
            ConnectTarget::Server(url) => {
                let overlays = self.overlays.overlays().await?;
                if overlays.is_built_in(url) {
                    self.rows.sign_in(request.user, url).await
                } else {
                    self.rows.sign_in_custom(request.user, url).await
                }
            }
            ConnectTarget::App(app) => {
                let slug = ConnectorId::parse(app.as_str()).map_err(Report::new)?;
                Err(SourceRefusal::Unsupported(ConnectorKey::App(slug)).into())
            }
        }
    }

    /// A sign-in finishes on its OAuth redirect, which this source redeems
    /// only for a server outside the built-in directory. Nothing comes back
    /// to an app here.
    #[tracing::instrument(name = "custom.finish", skip_all, err)]
    async fn finish(&self, finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        let Finish::Redirect {
            redirect,
            may_finish,
        } = finish
        else {
            return Ok(None);
        };
        let overlays = self.overlays.overlays().await?;
        self.rows
            .finish_redirect(redirect, may_finish, |url| !overlays.is_built_in(url))
            .await
    }

    #[tracing::instrument(name = "custom.update", skip(self, user, change), err)]
    async fn update(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        change: &ConnectionChange,
    ) -> Result<(), Report> {
        match self.own_address(key).await? {
            Some(url) => self.rows.update(user, url, change).await,
            None => Err(SourceRefusal::NotFound(key.clone()).into()),
        }
    }

    /// Delete the row and the grant it holds, in either mode: the grant
    /// lives only in the row, with no provider to revoke it at. Removing a
    /// server the user does not hold succeeds; a built-in address is never
    /// touched from here.
    #[tracing::instrument(name = "custom.remove", skip(self, user), err)]
    async fn remove(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        _mode: RemoveMode,
    ) -> Result<Removal, Report> {
        match self.own_address(key).await? {
            Some(url) => self.rows.remove(user, url).await,
            None => Ok(Removal { revocation: None }),
        }
    }
}

/// Servers added by URL: the settings dialog and the `ConnectMcpServer` AI
/// tool both add through here, so a server added either way is the same
/// row.
#[async_trait::async_trait]
impl<S, O> integrations_core::source::ServerDirectory<McpServer> for CustomSource<S, O>
where
    S: McpServerStore,
    O: OAuthClient,
    anyhow::Error: From<S::Err>,
{
    /// Add `url` to the user's servers under `name`, enabled and optionally
    /// configured with static API-key authentication. A URL the user already
    /// has, in any spelling, is returned as it stands when `static_auth` is
    /// `None` (saving over it would wipe its grant). An agent may only add a
    /// public `https` server ([`SourceRefusal::NonPublic`]); an empty name is
    /// [`SourceRefusal::EmptyName`]. A server added at a built-in address
    /// cannot use static API-key auth; without static auth it is stored and
    /// answered as that app's row.
    #[tracing::instrument(name = "custom.add_server", skip(self, user, name, static_auth), err)]
    async fn add_server(
        &self,
        user: &UserId,
        url: &ServerUrl,
        name: &str,
        added_by: AddedBy,
        static_auth: Option<StaticServerAuth>,
    ) -> Result<SourceConnection<McpServer>, Report> {
        let overlays = self.overlays.overlays().await?;
        if overlays.is_built_in(url) && static_auth.is_some() {
            return Err(
                SourceRefusal::InvalidServerAuth(InvalidServerAuth::UnsupportedForApp).into(),
            );
        }
        let apps = || overlays.apps_at(url).map(SourceAppId::from).collect();
        if let Some(mut record) = self.rows.row_at(user, url).await? {
            if let Some(auth) = static_auth {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(SourceRefusal::EmptyName.into());
                }
                trimmed.clone_into(&mut record.server_name);
                record.static_auth = Some(auth);
                record.credentials = None;
                record.enabled = true;
                self.rows
                    .store()
                    .save(&record)
                    .await
                    .map_err(|error| anyhow::Error::from(error).into_rootcause())?;
            }
            return Ok(self.added(url, record, apps()));
        }

        let added_by = match added_by {
            AddedBy::User => server_directory::AddedBy::User,
            AddedBy::Agent => server_directory::AddedBy::Agent,
        };
        let added = ServerDirectory::new(self.rows.store().clone())
            .add(user.clone(), url.as_str(), name, added_by, static_auth)
            .await
            .map_err(|error| match error {
                AddServerError::NonPublicDestination(_) => {
                    Report::from(SourceRefusal::NonPublic(url.clone()))
                }
                AddServerError::EmptyName => Report::from(SourceRefusal::EmptyName),
                AddServerError::InvalidUrl(_) => Report::from(error),
                AddServerError::Store(error) => error.into_rootcause(),
            })?;

        Ok(self.added(url, added.record().clone(), apps()))
    }
}
