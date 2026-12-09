//! Pipedream as a source of connections: the rows with `provider =
//! 'pipedream'`, served through Pipedream Connect, its remote MCP server and
//! its Connect API proxy.

use crate::hosted_connections::{
    Grant, HostedRepo, HostedRow, Provider, Revocation, RevokeGrant, revoke_replaced,
};
use crate::pipedream::api::{McpUpstreamCall, PipedreamClient};
use crate::pipedream::models::{CatalogEntry, ConnectToken, PipedreamAccount, PipedreamConnection};
use crate::pipedream_outage_flag::{PipedreamOutage, unavailable};
use crate::reported;
use connectors_core::catalog;
use connectors_core::models::{
    ApiBytesResponse, ApiRequest, ApiResponse, ConnectStep, ConnectorId, ConnectorKey, Surfaces,
    Upstream,
};
use connectors_core::ports::{
    ApiConnection, GrantState, McpConnection, Source, SourceConnection, SourceKind, SourceRefusal,
};
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::sync::Arc;
use url::Url;

#[cfg(test)]
mod test;

/// What the Pipedream source needs from Pipedream.
///
/// `#[async_trait]` because the source and every connection it hands out
/// share one `Arc<dyn PipedreamVendor>`.
#[async_trait::async_trait]
pub(crate) trait PipedreamVendor: RevokeGrant {
    /// Pipedream's connectable app under `slug`, if there is one.
    async fn app(&self, slug: &str) -> Result<Option<CatalogEntry>, Report>;

    /// A short-lived token that opens Pipedream's hosted connect dialog for
    /// the user.
    async fn connect_token(&self, user: &MacroUserIdStr<'static>) -> Result<ConnectToken, Report>;

    /// The accounts Pipedream holds for the user to `slug`.
    async fn accounts(
        &self,
        user: &MacroUserIdStr<'static>,
        slug: &str,
    ) -> Result<Vec<PipedreamAccount>, Report>;

    /// Open an MCP session on Pipedream's remote server for `record`.
    async fn dial(&self, record: &PipedreamConnection) -> Result<McpServer, Report>;

    /// How to address Pipedream's remote server for `record`.
    async fn upstream(&self, record: &PipedreamConnection) -> Result<McpUpstreamCall, Report>;

    /// Call `record`'s app API through Pipedream's Connect proxy.
    async fn proxy(
        &self,
        record: &PipedreamConnection,
        request: ApiRequest,
    ) -> Result<ApiResponse, Report>;

    /// [`proxy`](Self::proxy), keeping the body byte for byte and reading
    /// no more than `limit` bytes of it.
    async fn proxy_bytes(
        &self,
        record: &PipedreamConnection,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse, Report>;
}

#[async_trait::async_trait]
impl RevokeGrant for PipedreamClient {
    async fn revoke(
        &self,
        _user: &MacroUserIdStr<'static>,
        account_id: &str,
    ) -> Result<(), Report> {
        self.delete_account(account_id).await.map_err(reported)
    }
}

#[async_trait::async_trait]
impl PipedreamVendor for PipedreamClient {
    async fn app(&self, slug: &str) -> Result<Option<CatalogEntry>, Report> {
        self.retrieve_app(slug).await.map_err(reported)
    }

    async fn connect_token(&self, user: &MacroUserIdStr<'static>) -> Result<ConnectToken, Report> {
        self.create_connect_token(user.as_ref())
            .await
            .map_err(reported)
    }

    async fn accounts(
        &self,
        user: &MacroUserIdStr<'static>,
        slug: &str,
    ) -> Result<Vec<PipedreamAccount>, Report> {
        self.list_accounts(user.as_ref(), slug)
            .await
            .map_err(reported)
    }

    async fn dial(&self, record: &PipedreamConnection) -> Result<McpServer, Report> {
        self.dial_mcp(record).await.map_err(reported)
    }

    async fn upstream(&self, record: &PipedreamConnection) -> Result<McpUpstreamCall, Report> {
        self.mcp_upstream(record).await.map_err(reported)
    }

    async fn proxy(
        &self,
        record: &PipedreamConnection,
        request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        PipedreamClient::proxy(self, record, request)
            .await
            .map_err(reported)
    }

    async fn proxy_bytes(
        &self,
        record: &PipedreamConnection,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse, Report> {
        PipedreamClient::proxy_bytes(self, record, request, limit)
            .await
            .map_err(reported)
    }
}

/// The Pipedream slug a new connection to `app` is made under.
///
/// An alias names the app's newer Pipedream app (`slack_v2` for `slack`),
/// which is the one Pipedream offers to connect; the app's own slug
/// otherwise.
fn connect_slug(app: &ConnectorId) -> &str {
    let slugs = catalog::slugs_of(app);
    slugs.last().copied().unwrap_or(app.as_str())
}

/// The catalog app a key names, or the refusal for a server added by URL.
fn app_of(key: &ConnectorKey) -> Result<&ConnectorId, Report> {
    match key {
        ConnectorKey::App(app) => Ok(app),
        ConnectorKey::Server(_) => {
            Err(Report::new(SourceRefusal::Unsupported(key.clone())).into_dynamic())
        }
    }
}

/// Pipedream as a [`Source`].
///
/// While the outage switch is on for a user, nothing here calls Pipedream
/// for them: connecting, addressing, dialing and calling their apps fail at
/// once with [`unavailable`], and removing skips the revocation. Their rows
/// are still listed, from Macro's own table.
pub(crate) struct PipedreamSource {
    vendor: Arc<dyn PipedreamVendor>,
    repo: HostedRepo,
    outage: Arc<dyn PipedreamOutage>,
}

impl PipedreamSource {
    /// A source over `vendor` and the Pipedream rows of `repo`, switched off
    /// per user by `outage`.
    pub(crate) fn new(
        vendor: Arc<dyn PipedreamVendor>,
        repo: HostedRepo,
        outage: Arc<dyn PipedreamOutage>,
    ) -> Self {
        Self {
            vendor,
            repo,
            outage,
        }
    }

    /// [`unavailable`] when the outage switch is on for `user`.
    async fn ensure_up(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        ensure_up(self.outage.as_ref(), user).await
    }

    fn connection(&self, row: HostedRow) -> Result<SourceConnection<McpServer>, Report> {
        let app = ConnectorId::parse(&row.app_slug).map_err(Report::new)?;
        let record = PipedreamConnection {
            user_id: row.user,
            app_slug: row.app_slug.clone(),
            server_name: row.server_name.clone(),
            account_id: row.account_id,
            enabled: row.enabled,
        };
        let connection = Arc::new(PipedreamApp {
            vendor: self.vendor.clone(),
            outage: self.outage.clone(),
            record,
        });

        Ok(SourceConnection {
            source: SourceKind::Pipedream,
            key: ConnectorKey::App(app),
            source_id: row.app_slug,
            name: row.server_name,
            enabled: row.enabled,
            // Pipedream refreshes its grants itself and reports no failed
            // one without a call per account.
            grant: GrantState::Working,
            mcp: Some(connection.clone()),
            api: Some(connection),
        })
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for PipedreamSource {
    fn kind(&self) -> SourceKind {
        SourceKind::Pipedream
    }

    #[tracing::instrument(skip_all, err)]
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        let rows = self.repo.list(user).await?;

        // A row under a slug that is not one cannot be any app; skip it
        // rather than fail every other connection.
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                self.connection(row)
                    .inspect_err(|error| tracing::warn!(error = ?error, "skipping a malformed Pipedream row"))
                    .ok()
            })
            .collect())
    }

    /// Every app in Pipedream's directory, with MCP tools and its REST API.
    #[tracing::instrument(skip(self), fields(app = %app), err)]
    async fn supports(&self, app: &ConnectorId) -> Result<Option<Surfaces>, Report> {
        let listed = self.vendor.app(connect_slug(app)).await?;
        Ok(listed.map(|_| {
            Surfaces::new(true, true)
                .naming_account(true)
                .downloading(true)
        }))
    }

    #[tracing::instrument(skip(self), fields(app = %app), err)]
    async fn holders(&self, app: &ConnectorId) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        self.repo.holders(&catalog::slugs_of(app)).await
    }

    /// Pipedream's remote server scoped to the user and the app's Pipedream
    /// slug. Pipedream scopes a call by those two alone, so it lists the
    /// app's tools for a user with no account there yet, and answers a call
    /// with its own error.
    #[tracing::instrument(skip(self, user), fields(app = %app), err)]
    async fn address_unconnected(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<Upstream>, Report> {
        self.ensure_up(user).await?;
        let record = PipedreamConnection {
            user_id: user.clone(),
            app_slug: connect_slug(app).to_owned(),
            server_name: app.to_string(),
            account_id: String::new(),
            enabled: false,
        };
        let connection = PipedreamApp {
            vendor: self.vendor.clone(),
            outage: self.outage.clone(),
            record,
        };

        McpConnection::upstream(&connection).await.map(Some)
    }

    /// Pipedream's hosted connect dialog, opened on the app's Pipedream slug.
    #[tracing::instrument(skip(self, user), fields(key = %key), err)]
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<ConnectStep, Report> {
        let app = app_of(key)?;
        self.ensure_up(user).await?;
        // Pipedream's directory is its own: an app it does not list cannot
        // be connected through it.
        if self.vendor.app(connect_slug(app)).await?.is_none() {
            return Err(Report::new(SourceRefusal::Unsupported(key.clone())).into_dynamic());
        }
        let token = self.vendor.connect_token(user).await?;

        // The link opens the same flow in a tab, deep-linked to the app.
        let mut link = Url::parse(&token.connect_link_url).map_err(Report::new)?;
        link.query_pairs_mut().append_pair("app", connect_slug(app));

        Ok(ConnectStep::EmbeddedDialog {
            token: token.token,
            expires_at: token.expires_at,
            link,
        })
    }

    /// Record the account Pipedream holds for the user to `app`.
    ///
    /// Nothing the browser reports is trusted: Pipedream lists the accounts
    /// connected for this user, and the newest one to any of the app's
    /// slugs is stored and turned on, replacing whatever row the user held
    /// for the app.
    #[tracing::instrument(skip(self, user), fields(app = %app), err)]
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<SourceConnection<McpServer>, Report> {
        self.ensure_up(user).await?;
        let slugs = catalog::slugs_of(app);
        let mut accounts = Vec::new();
        for slug in &slugs {
            accounts.extend(self.vendor.accounts(user, slug).await?);
        }
        let newest = accounts
            .into_iter()
            .filter(|account| account.external_user_id.as_deref() == Some(user.as_ref()))
            .max_by_key(|account| account.created_at)
            .ok_or_else(|| {
                Report::new(SourceRefusal::NotFound(ConnectorKey::App(app.clone()))).into_dynamic()
            })?;

        let row = HostedRow {
            user: user.clone(),
            app_slug: newest.app_slug,
            server_name: newest.app_name,
            account_id: newest.id,
            enabled: true,
        };
        let replaced = self.repo.replace(&row, &slugs).await?;
        let kept = Grant {
            provider: Provider::Pipedream,
            account_id: row.account_id.clone(),
        };
        revoke_replaced(user, &kept, replaced, |provider| match provider {
            Provider::Pipedream => Some(self.vendor.clone() as Arc<dyn RevokeGrant>),
        })
        .await;

        let stored = self
            .repo
            .list(user)
            .await?
            .into_iter()
            .find(|stored| stored.app_slug == row.app_slug)
            .ok_or_else(|| rootcause::report!("the stored Pipedream row disappeared"))?;
        self.connection(stored)
    }

    #[tracing::instrument(skip(self, user), fields(key = %key), err)]
    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> Result<(), Report> {
        let app = app_of(key)?;
        let changed = self
            .repo
            .set_enabled(user, &catalog::slugs_of(app), enabled)
            .await?;
        if changed == 0 {
            return Err(Report::new(SourceRefusal::NotFound(key.clone())).into_dynamic());
        }

        Ok(())
    }

    #[tracing::instrument(skip(self, user, name), fields(key = %key), err)]
    async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        name: &str,
    ) -> Result<(), Report> {
        let app = app_of(key)?;
        let changed = self
            .repo
            .rename(user, &catalog::slugs_of(app), name)
            .await?;
        if changed == 0 {
            return Err(Report::new(SourceRefusal::NotFound(key.clone())).into_dynamic());
        }

        Ok(())
    }

    /// Revoke the user's Pipedream accounts for the app, then delete the
    /// rows. Revoking is best effort and safe to repeat, so a failure there
    /// never strands the row.
    #[tracing::instrument(skip(self, user), fields(key = %key), err)]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), Report> {
        self.remove_revoking(user, key, Revocation::BestEffort)
            .await
    }

    /// As `remove`, but a failed revocation keeps the rows and fails.
    #[tracing::instrument(skip(self, user), fields(key = %key), err)]
    async fn close(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), Report> {
        self.remove_revoking(user, key, Revocation::Required).await
    }
}

impl PipedreamSource {
    async fn remove_revoking(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        revocation: Revocation,
    ) -> Result<(), Report> {
        let app = app_of(key)?;
        let slugs = catalog::slugs_of(app);
        let held: Vec<HostedRow> = self
            .repo
            .list(user)
            .await?
            .into_iter()
            .filter(|row| slugs.contains(&row.app_slug.as_str()))
            .collect();

        // In an outage the revocation is not tried: removing still deletes
        // the rows, closing fails as it would on a refused revocation.
        let down = self.outage.in_outage(user).await;
        for row in &held {
            let revoked = if down {
                Err(unavailable())
            } else {
                self.vendor.revoke(user, &row.account_id).await
            };
            revocation.settle(revoked, "pipedream_account")?;
        }

        self.repo.delete(user, &slugs).await
    }
}

/// [`unavailable`] when `outage` is on for `user`.
async fn ensure_up(
    outage: &dyn PipedreamOutage,
    user: &MacroUserIdStr<'static>,
) -> Result<(), Report> {
    if outage.in_outage(user).await {
        return Err(unavailable());
    }
    Ok(())
}

/// One Pipedream connection, used for MCP and for its app's API.
struct PipedreamApp {
    vendor: Arc<dyn PipedreamVendor>,
    outage: Arc<dyn PipedreamOutage>,
    record: PipedreamConnection,
}

impl PipedreamApp {
    async fn ensure_up(&self) -> Result<(), Report> {
        ensure_up(self.outage.as_ref(), &self.record.user_id).await
    }
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for PipedreamApp {
    async fn dial(&self) -> Result<McpServer, Report> {
        self.ensure_up().await?;
        self.vendor.dial(&self.record).await
    }

    async fn upstream(&self) -> Result<Upstream, Report> {
        self.ensure_up().await?;
        let call = self.vendor.upstream(&self.record).await?;
        Ok(Upstream::new(
            call.url,
            Some(call.bearer_token),
            call.headers,
        ))
    }
}

#[async_trait::async_trait]
impl ApiConnection for PipedreamApp {
    fn credential_identity(&self) -> Option<&str> {
        Some(&self.record.account_id)
    }

    fn downloads_bytes(&self) -> bool {
        true
    }

    async fn call(&self, request: ApiRequest) -> Result<ApiResponse, Report> {
        self.ensure_up().await?;
        self.vendor.proxy(&self.record, request).await
    }

    async fn call_bytes(
        &self,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse, Report> {
        self.ensure_up().await?;
        self.vendor.proxy_bytes(&self.record, request, limit).await
    }
}
