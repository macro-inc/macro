//! Composio as a [`Source`]: the rows of `composio_connections`, connected
//! through Composio's hosted connect link, used through Composio's proxy
//! (API) and tool router sessions (MCP).

use crate::composio::api::{ComposioClient, ProxyTarget, SessionRefused};
use crate::composio::apps::{ComposioAppCatalog, ComposioAppMap};
use crate::composio::links::{ComposioLinks, StartedLink};
use crate::composio::models::{
    AccountStatus, AuthConfig, ComposioApp, ComposioId, ComposioRow, ConnectLink, ListedAccount,
    ToolSession,
};
use crate::composio::repo::ComposioRepo;
use crate::hosted_connections::Revocation;
use connectors_core::catalog;
use connectors_core::models::{
    ApiRequest, ApiResponse, ConnectStep, ConnectorId, ConnectorKey, Surfaces, Upstream,
    UpstreamFailed,
};
use connectors_core::ports::{
    ApiConnection, GrantState, McpConnection, Source, SourceConnection, SourceKind, SourceRefusal,
};
use http::HeaderMap;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// How long one user's account statuses are reused: every resolution asks.
const STATUS_TTL: Duration = Duration::from_secs(60);

/// What the Composio source needs from Composio.
///
/// `#[async_trait]` because the source and every connection it hands out
/// share one `Arc<dyn ComposioVendor>`.
#[async_trait::async_trait]
pub(crate) trait ComposioVendor: Send + Sync {
    /// Composio's hosted connect page on `app` for `user`.
    async fn connect_link(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ComposioApp,
    ) -> Result<ConnectLink, Report>;

    /// The active accounts Composio holds for `user` to `app`.
    async fn accounts(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ComposioApp,
    ) -> Result<Vec<ListedAccount>, Report>;

    /// The project's enabled auth configs.
    async fn auth_configs(&self) -> Result<Vec<AuthConfig>, Report>;

    /// The status of every account Composio holds for `user`, by id.
    async fn statuses(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<HashMap<String, AccountStatus>, Report>;

    /// Delete an account at Composio; one already gone is not an error.
    async fn delete_account(&self, account: &ComposioId) -> Result<(), Report>;

    /// A tool router session serving `toolkit` through `account`.
    async fn tool_session(
        &self,
        user: &MacroUserIdStr<'static>,
        toolkit: &ComposioId,
        account: &ComposioId,
    ) -> Result<ToolSession, Report>;

    /// End a tool router session, best effort.
    async fn end_tool_session(&self, session_id: &str);

    /// Open an MCP session on a tool router session's server.
    async fn dial(&self, session: &ToolSession) -> Result<McpServer, Report>;

    /// The headers the tool router session server at `mcp_url` takes;
    /// refused for a server off Composio's host.
    fn mcp_headers(&self, mcp_url: &url::Url) -> Result<HeaderMap, Report>;

    /// Call the app's API through Composio's proxy.
    async fn proxy(&self, target: &ProxyTarget, request: ApiRequest)
    -> Result<ApiResponse, Report>;
}

#[async_trait::async_trait]
impl ComposioVendor for ComposioClient {
    async fn connect_link(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ComposioApp,
    ) -> Result<ConnectLink, Report> {
        self.create_connect_link(user, app).await
    }

    async fn accounts(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ComposioApp,
    ) -> Result<Vec<ListedAccount>, Report> {
        self.list_accounts(user, app).await
    }

    async fn auth_configs(&self) -> Result<Vec<AuthConfig>, Report> {
        self.list_auth_configs().await
    }

    async fn statuses(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<HashMap<String, AccountStatus>, Report> {
        self.account_statuses(user).await
    }

    async fn delete_account(&self, account: &ComposioId) -> Result<(), Report> {
        ComposioClient::delete_account(self, account).await
    }

    async fn tool_session(
        &self,
        user: &MacroUserIdStr<'static>,
        toolkit: &ComposioId,
        account: &ComposioId,
    ) -> Result<ToolSession, Report> {
        self.create_tool_session(user, toolkit, account).await
    }

    async fn end_tool_session(&self, session_id: &str) {
        self.delete_tool_session(session_id).await;
    }

    async fn dial(&self, session: &ToolSession) -> Result<McpServer, Report> {
        ComposioClient::dial(self, session).await
    }

    fn mcp_headers(&self, mcp_url: &url::Url) -> Result<HeaderMap, Report> {
        ComposioClient::mcp_headers(self, mcp_url)
    }

    async fn proxy(
        &self,
        target: &ProxyTarget,
        request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        ComposioClient::proxy(self, target, request).await
    }
}

/// The tool router sessions minted in this process, by connected account:
/// reused until one fails to open, so dialing and the egress proxy don't mint
/// one per call. One mint per account runs at a time, so callers arriving
/// together on a cold cache share one session instead of leaking the rest.
#[derive(Default)]
pub(crate) struct SessionCache {
    sessions: Mutex<HashMap<ComposioId, ToolSession>>,
    minting: Mutex<HashMap<ComposioId, Arc<tokio::sync::Mutex<()>>>>,
}

impl SessionCache {
    /// The gate one account's mints go through.
    fn gate(&self, account: &ComposioId) -> Arc<tokio::sync::Mutex<()>> {
        self.minting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(account.clone())
            .or_default()
            .clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<ComposioId, ToolSession>> {
        // A panic while the map was held leaves it whole: every write is one
        // insert or remove.
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The cached session for `account`.
    fn cached(&self, account: &ComposioId) -> Option<ToolSession> {
        self.lock().get(account).cloned()
    }

    /// Cache `session` for `account`, sweeping the mint gates of accounts
    /// with no session left.
    fn keep(&self, account: ComposioId, session: ToolSession) {
        let mut sessions = self.lock();
        sessions.insert(account, session);
        self.minting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|held, gate| sessions.contains_key(held) || Arc::strong_count(gate) > 1);
    }

    /// Forget `account`'s session, answering it so it can be ended.
    fn take(&self, account: &ComposioId) -> Option<ToolSession> {
        self.lock().remove(account)
    }

    /// Forget `account`'s session if it is still `failed`, leaving it to
    /// whoever else holds it (the egress proxy).
    fn forget(&self, account: &ComposioId, failed: &ToolSession) {
        let mut sessions = self.lock();
        if sessions
            .get(account)
            .is_some_and(|cached| cached.session_id == failed.session_id)
        {
            sessions.remove(account);
        }
    }
}

/// One user's account statuses, by account id.
type Statuses = HashMap<String, AccountStatus>;

/// Each user's statuses and when they were read.
type StatusMap = HashMap<MacroUserIdStr<'static>, (Statuses, Instant)>;

/// Each user's account statuses, read through a short per-process cache so
/// resolving a user's connections asks Composio at most once a minute.
#[derive(Default)]
struct StatusCache {
    statuses: Mutex<StatusMap>,
}

impl StatusCache {
    fn lock(&self) -> std::sync::MutexGuard<'_, StatusMap> {
        self.statuses.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fresh(&self, user: &MacroUserIdStr<'static>) -> Option<HashMap<String, AccountStatus>> {
        self.lock()
            .get(user)
            .filter(|(_, read_at)| read_at.elapsed() < STATUS_TTL)
            .map(|(statuses, _)| statuses.clone())
    }

    fn keep(&self, user: &MacroUserIdStr<'static>, statuses: HashMap<String, AccountStatus>) {
        let mut cache = self.lock();
        cache.retain(|_, (_, read_at)| read_at.elapsed() < STATUS_TTL);
        cache.insert(user.clone(), (statuses, Instant::now()));
    }

    fn forget(&self, user: &MacroUserIdStr<'static>) {
        self.lock().remove(user);
    }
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

/// Composio as a [`Source`].
pub(crate) struct ComposioSource {
    vendor: Arc<dyn ComposioVendor>,
    repo: ComposioRepo,
    apps: Arc<ComposioAppCatalog>,
    links: Arc<dyn ComposioLinks>,
    sessions: Arc<SessionCache>,
    statuses: StatusCache,
}

impl ComposioSource {
    /// A source over `vendor` and `repo`, serving the apps of Composio's
    /// enabled auth configs (`apps`), keeping started links in `links`.
    /// Built once per process: the session and status caches live here.
    pub(crate) fn new(
        vendor: Arc<dyn ComposioVendor>,
        repo: ComposioRepo,
        apps: Arc<ComposioAppCatalog>,
        links: Arc<dyn ComposioLinks>,
    ) -> Self {
        Self {
            vendor,
            repo,
            apps,
            links,
            sessions: Arc::default(),
            statuses: StatusCache::default(),
        }
    }

    /// The app `app` if Composio serves it now, or the refusal.
    async fn app(&self, app: &ConnectorId) -> Result<ComposioApp, Report> {
        self.apps.app(app).await.ok_or_else(|| {
            Report::new(SourceRefusal::Unsupported(ConnectorKey::App(app.clone()))).into_dynamic()
        })
    }

    /// The user's account statuses, cached; `None` when Composio can't be
    /// read, so an outage there never hides a connection.
    async fn statuses(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Option<HashMap<String, AccountStatus>> {
        if let Some(statuses) = self.statuses.fresh(user) {
            return Some(statuses);
        }
        match self.vendor.statuses(user).await {
            Ok(statuses) => {
                self.statuses.keep(user, statuses.clone());
                Some(statuses)
            }
            Err(error) => {
                tracing::warn!(error = ?error, "could not read Composio account statuses; counting them as working");
                None
            }
        }
    }

    /// `row` as a connection. One to an app Composio no longer serves (its
    /// auth config deleted or disabled, or a source above it serving it)
    /// provides nothing (the rules don't count it), but is still listed, so
    /// closing the account deletes it at Composio. Its grant is Composio's account
    /// status: one no longer active, or gone, needs reauth.
    fn connection(
        &self,
        row: ComposioRow,
        statuses: Option<&HashMap<String, AccountStatus>>,
        apps: &ComposioAppMap,
    ) -> Result<SourceConnection<McpServer>, Report> {
        let app = ConnectorId::parse(&row.app_slug).map_err(Report::new)?;
        let account = ComposioId::parse(&row.connected_account_id)?;
        let grant = match statuses {
            None => GrantState::Working,
            Some(statuses) => statuses
                .get(&row.connected_account_id)
                .map_or(GrantState::Dead, |status| status.grant()),
        };
        let connection = apps.get(&app).map(|configured| {
            Arc::new(ComposioAppConnection {
                vendor: self.vendor.clone(),
                sessions: self.sessions.clone(),
                user: row.user.clone(),
                toolkit: configured.toolkit.clone(),
                target: ProxyTarget {
                    app: app.clone(),
                    account,
                },
            })
        });

        Ok(SourceConnection {
            source: SourceKind::Composio,
            key: ConnectorKey::App(app),
            source_id: row.app_slug,
            name: row.server_name,
            enabled: row.enabled,
            grant,
            mcp: connection
                .clone()
                .map(|connection| connection as Arc<dyn McpConnection<McpServer>>),
            api: connection.map(|connection| connection as Arc<dyn ApiConnection>),
        })
    }

    /// The user's rows for `app`, under any of its slugs.
    async fn held(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<ComposioRow>, Report> {
        let slugs = catalog::slugs_of(app);
        Ok(self
            .repo
            .list(user)
            .await?
            .into_iter()
            .filter(|row| slugs.contains(&row.app_slug.as_str()))
            .collect())
    }

    /// Delete an account at Composio and end its cached session.
    async fn delete_at_composio(&self, account: &str) -> Result<(), Report> {
        let id = ComposioId::parse(account)?;
        if let Some(session) = self.sessions.take(&id) {
            self.vendor.end_tool_session(&session.session_id).await;
        }
        self.vendor.delete_account(&id).await
    }

    async fn remove_revoking(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        revocation: Revocation,
    ) -> Result<(), Report> {
        let app = app_of(key)?;
        for row in self.held(user, app).await? {
            let deleted = self.delete_at_composio(&row.connected_account_id).await;
            revocation.settle(deleted, "composio_connection")?;
        }

        self.statuses.forget(user);
        self.repo.delete(user, &catalog::slugs_of(app)).await
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for ComposioSource {
    fn kind(&self) -> SourceKind {
        SourceKind::Composio
    }

    #[tracing::instrument(name = "composio.connections", skip_all, fields(rows = tracing::field::Empty, statuses_read = tracing::field::Empty), err)]
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        let rows = self.repo.list(user).await?;
        let span = tracing::Span::current();
        span.record("rows", rows.len());
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let (statuses, apps) = futures::join!(self.statuses(user), self.apps.apps());
        span.record("statuses_read", statuses.is_some());

        // A malformed row cannot be any app; skip it rather than fail every
        // other connection.
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                self.connection(row, statuses.as_ref(), &apps)
                    .inspect_err(
                        |error| tracing::warn!(error = ?error, "skipping a malformed Composio row"),
                    )
                    .ok()
            })
            .collect())
    }

    /// Every app Composio serves now, with MCP tools and its REST API. File
    /// downloads are not offered: Composio's proxy answers binary bodies as
    /// links to its own storage.
    async fn supports(&self, app: &ConnectorId) -> Result<Option<Surfaces>, Report> {
        Ok(self
            .apps
            .apps()
            .await
            .contains_key(app)
            .then(|| Surfaces::new(true, true).naming_account(true)))
    }

    #[tracing::instrument(name = "composio.holders", skip(self), fields(app = %app), err)]
    async fn holders(&self, app: &ConnectorId) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        self.repo.holders(&catalog::slugs_of(app)).await
    }

    /// Composio's hosted connect page, for the app's auth config. The app
    /// opens it in a tab and polls `complete_connect`, which accepts only
    /// the account this link makes: the link is kept as the user's latest
    /// for the app.
    #[tracing::instrument(name = "composio.start_connect", skip(self, user), fields(key = %key, account_named = tracing::field::Empty), err)]
    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<ConnectStep, Report> {
        let app = self.app(app_of(key)?).await?;
        let started_at = chrono::Utc::now();
        let link = self.vendor.connect_link(user, &app).await?;
        tracing::Span::current().record("account_named", link.connected_account_id.is_some());
        self.links
            .save(
                user,
                &app.app,
                &StartedLink {
                    account: link
                        .connected_account_id
                        .as_ref()
                        .map(|id| id.as_str().to_owned()),
                    started_at,
                },
            )
            .await?;

        Ok(ConnectStep::OpenUrl(link.redirect_url))
    }

    /// Record the account the user's latest connect link for `app` made.
    ///
    /// Nothing the browser reports is trusted: Composio lists the active
    /// accounts of this user under the app's auth config, and only the one
    /// the link made (or, when Composio named none, the newest made since
    /// the link was asked for) is stored and turned on. An older account,
    /// left by a remove that couldn't delete it or by another tab, never
    /// completes the connect: until the link's account is active, this is
    /// not found. Every other active account listed, and the one the row
    /// held before, is deleted at Composio (best effort): none is used.
    #[tracing::instrument(name = "composio.complete_connect", skip(self, user), fields(app = %app), err)]
    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<SourceConnection<McpServer>, Report> {
        let not_found =
            || Report::new(SourceRefusal::NotFound(ConnectorKey::App(app.clone()))).into_dynamic();
        let configured = self.app(app).await?;
        let link = self.links.latest(user, app).await?.ok_or_else(|| {
            tracing::warn!("completing a Composio connect with no started link");
            not_found()
        })?;
        let listed = self.vendor.accounts(user, &configured).await?;
        let newest = listed
            .iter()
            .filter(|account| link.made(account))
            .max_by_key(|account| account.created_at)
            .ok_or_else(not_found)?;
        ComposioId::parse(&newest.id)?;

        let row = ComposioRow {
            user: user.clone(),
            app_slug: app.as_str().to_owned(),
            server_name: configured.name.clone(),
            auth_config_id: newest.auth_config_id.clone(),
            connected_account_id: newest.id.clone(),
            enabled: true,
        };
        let replaced = self.repo.upsert(&row).await?;
        self.statuses.forget(user);

        // Clean-up after the new row is stored, so a failure here never
        // loses the connection.
        let mut stale: Vec<String> = listed
            .iter()
            .filter(|account| account.id != newest.id)
            .map(|account| account.id.clone())
            .collect();
        if let Some(replaced) = replaced
            && !stale.contains(&replaced)
        {
            stale.push(replaced);
        }
        for id in stale {
            let _ = self
                .delete_at_composio(&id)
                .await
                .inspect_err(|error| tracing::warn!(error = ?error, "could not delete a replaced Composio account"));
        }

        // The link stays until it expires, so a repeated poll completes the
        // same way, and a newer link is never cleared by an older one.

        let stored = self
            .held(user, app)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| rootcause::report!("the stored Composio row disappeared"))?;
        let apps = self.apps.apps().await;
        self.connection(stored, None, &apps)
    }

    #[tracing::instrument(name = "composio.set_enabled", skip(self, user), fields(key = %key), err)]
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

    #[tracing::instrument(name = "composio.rename", skip(self, user, name), fields(key = %key), err)]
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

    /// Delete the user's accounts for the app at Composio, then the rows.
    /// Deleting at Composio is best effort, so a failure there never strands
    /// the row. Composio dropping its credentials does not revoke the grant
    /// at the vendor, so nothing is reported about it.
    #[tracing::instrument(name = "composio.remove", skip(self, user), fields(key = %key), err)]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), Report> {
        self.remove_revoking(user, key, Revocation::BestEffort)
            .await
    }

    /// As `remove`, but a failed delete at Composio keeps the rows and fails.
    #[tracing::instrument(name = "composio.close", skip(self, user), fields(key = %key), err)]
    async fn close(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), Report> {
        self.remove_revoking(user, key, Revocation::Required).await
    }
}

/// One Composio account, used for MCP (a tool router session) and for its
/// app's API (the proxy).
struct ComposioAppConnection {
    vendor: Arc<dyn ComposioVendor>,
    sessions: Arc<SessionCache>,
    user: MacroUserIdStr<'static>,
    toolkit: ComposioId,
    target: ProxyTarget,
}

impl ComposioAppConnection {
    /// The cached tool router session, or a new one, minted once however
    /// many callers ask at the same time.
    async fn session(&self) -> Result<ToolSession, Report> {
        let account = &self.target.account;
        if let Some(session) = self.sessions.cached(account) {
            return Ok(session);
        }

        let gate = self.sessions.gate(account);
        let _minting = gate.lock().await;
        // Another caller may have minted while this one waited.
        match self.sessions.cached(account) {
            Some(session) => Ok(session),
            None => self.mint().await,
        }
    }

    /// A new tool router session, cached for the next caller.
    async fn mint(&self) -> Result<ToolSession, Report> {
        let session = self
            .vendor
            .tool_session(&self.user, &self.toolkit, &self.target.account)
            .await?;
        self.sessions
            .keep(self.target.account.clone(), session.clone());
        Ok(session)
    }
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for ComposioAppConnection {
    /// The session's server. A session whose handshake fails in any way is
    /// dropped from the cache, so the next call mints a fresh one. It is
    /// forgotten, never ended: the egress proxy may still hold it. Only a
    /// refusal, which says the session itself is gone, is retried at once on
    /// a new session; any other failure is returned, so an outage at Composio
    /// costs one mint per call, not two.
    async fn dial(&self) -> Result<McpServer, Report> {
        let session = self.session().await?;
        let error = match self.vendor.dial(&session).await {
            Ok(server) => return Ok(server),
            Err(error) => error,
        };
        self.sessions.forget(&self.target.account, &session);
        if error.downcast_current_context::<SessionRefused>().is_none() {
            tracing::warn!(error = ?error, "a Composio tool router session failed to open; dropped it");
            return Err(error);
        }

        tracing::warn!("Composio refused a cached tool router session; minting another");
        let session = self.session().await?;
        let dialed = self.vendor.dial(&session).await;
        if dialed.is_err() {
            self.sessions.forget(&self.target.account, &session);
        }
        dialed
    }

    /// The session's server, for the egress proxy, with the API key it
    /// takes as a header. A call through it that fails forgets the session,
    /// as a failed [`dial`](Self::dial) does.
    async fn upstream(&self) -> Result<Upstream, Report> {
        let session = self.session().await?;
        let headers = self.vendor.mcp_headers(&session.mcp_url)?;
        let sessions = Arc::clone(&self.sessions);
        let account = self.target.account.clone();
        let failed = session.clone();
        Ok(
            Upstream::new(session.mcp_url, None, headers).reporting_failures_to(
                UpstreamFailed::new(move || {
                    sessions.forget(&account, &failed);
                }),
            ),
        )
    }
}

#[async_trait::async_trait]
impl ApiConnection for ComposioAppConnection {
    fn credential_identity(&self) -> Option<&str> {
        Some(self.target.account.as_str())
    }

    async fn call(&self, request: ApiRequest) -> Result<ApiResponse, Report> {
        self.vendor.proxy(&self.target, request).await
    }
}
