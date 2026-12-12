//! Composio as a [`Source`]: the rows of `composio_connections`, connected
//! through Composio's hosted connect link, used through Composio's proxy
//! (API) and tool router sessions (MCP).

use crate::api::{ComposioClient, ProxyTarget, SessionRefused};
use crate::apps::{ComposioAppCatalog, ComposioAppMap, toolkit_of_slug};
use crate::links::{ComposioLinks, StartedLink};
use crate::models::{
    AccountStatus, AuthConfig, ComposioApp, ComposioId, ComposioRow, ConnectLink, ListedAccount,
    ToolSession,
};
use crate::repo::ComposioRepo;
use http::HeaderMap;
use integrations_core::models::{
    ApiBytesResponse, ApiRequest, ApiResponse, ConnectStep, ConnectorId, ConnectorKey, Upstream,
    UpstreamFailed,
};
use integrations_core::ports::{GrantState, SourceRefusal};
use integrations_core::served::{ConnectionRef, ServedBy, ServedResult};
use integrations_core::serving::{SourceApp, SourceAppId};
use integrations_core::source::{
    ApiConnection, ApiConnectionTraits, ApiTraits, ConnectRequest, ConnectTarget, ConnectionChange,
    Dialed, Finish, Finished, Holders, McpConnection, Provider, Removal, RemoveMode, Source,
    SourceConnection, SourceId, SourceInfo,
};
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::collections::{BTreeSet, HashMap};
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
pub trait ComposioVendor: Send + Sync {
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
pub struct SessionCache {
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

/// Composio's id in `sources.id`.
pub const ID: SourceId = SourceId::new("composio");

/// What Composio declares about itself: a third party holding the grants,
/// its proxy naming the account but carrying no raw bodies.
pub const INFO: SourceInfo = SourceInfo {
    id: ID,
    provider: Provider {
        key: "composio",
        name: "Composio",
        third_party: true,
    },
    api: ApiTraits {
        names_account: true,
        downloads: false,
    },
};

fn refusal(refusal: SourceRefusal) -> Report {
    Report::new(refusal).into_dynamic()
}

/// The slug a handle names, or the refusal for a server added by URL.
fn slug_of(key: &ConnectorKey) -> Result<&str, Report> {
    match key {
        ConnectorKey::App(app) => Ok(app.as_str()),
        ConnectorKey::Server(_) => Err(refusal(SourceRefusal::Unsupported(key.clone()))),
    }
}

/// The refusal for a toolkit Composio has no enabled auth config for.
fn unsupported(toolkit: &SourceAppId) -> Report {
    match ConnectorId::parse(toolkit.as_str()) {
        Ok(id) => refusal(SourceRefusal::Unsupported(ConnectorKey::App(id))),
        Err(_) => rootcause::report!("Composio has no toolkit `{toolkit}`").into_dynamic(),
    }
}
/// Composio as a [`Source`].
pub struct ComposioSource {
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
    pub fn new(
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

    /// The toolkit `toolkit` names (a source app), or the refusal when
    /// Composio has no enabled auth config for it now.
    async fn app(&self, toolkit: &SourceAppId) -> Result<ComposioApp, Report> {
        self.apps
            .by_toolkit(toolkit)
            .await
            .ok_or_else(|| unsupported(toolkit))
    }

    /// The app a new connection to `toolkit` is made for. The catalog only
    /// sends a connect here for a toolkit it has Composio serve, so a toolkit
    /// with no enabled auth config is the project's setup, not the user's
    /// doing: logged by name and refused as misconfigured.
    async fn connectable_app(&self, toolkit: &SourceAppId) -> Result<ComposioApp, Report> {
        if let Some(app) = self.apps.by_toolkit(toolkit).await {
            return Ok(app);
        }
        tracing::warn!(
            toolkit = toolkit.as_str(),
            "connecting a Composio toolkit with no enabled auth config in the project (or Composio's list could not be read)"
        );
        Err(
            rootcause::report!("Composio has no enabled auth config for toolkit `{toolkit}`")
                .context(SourceRefusal::Misconfigured)
                .into_dynamic(),
        )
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

    /// `row` as a connection. One whose auth config is no longer enabled
    /// (deleted, disabled, or the app moved to another toolkit) provides
    /// nothing, but is still listed, so closing the account deletes it at
    /// Composio: its account belongs to that config and can't be used under
    /// another. Its grant is Composio's account status: one no longer
    /// active, or gone, needs reauth.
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
        let configured = apps
            .values()
            .find(|configured| configured.auth_config_id.as_str() == row.auth_config_id);
        // A row whose auth config is gone still names its toolkit, so the
        // catalog can tell what it was: the toolkit its app is served by
        // now, so it reads as that app's connection to make again.
        let toolkit = configured.map_or_else(
            || toolkit_of_slug(&row.app_slug),
            |configured| SourceAppId::parse(configured.toolkit.as_str()).ok(),
        );
        let connection = configured.map(|configured| {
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
            integration: row
                .integration_id
                .as_deref()
                .and_then(|id| ConnectorId::parse(id).ok()),
            id: ConnectionRef::new(row.connected_account_id.as_str()),
            key: ConnectorKey::App(app),
            apps: toolkit.into_iter().collect(),
            name: row.server_name,
            icon: None,
            enabled: row.enabled,
            grant,
            auth: None,
            mcp: connection
                .clone()
                .map(|connection| connection as Arc<dyn McpConnection<McpServer>>),
            api: connection.map(|connection| connection as Arc<dyn ApiConnection>),
        })
    }

    /// The user's rows stored under `slug`.
    async fn held(
        &self,
        user: &MacroUserIdStr<'static>,
        slug: &str,
    ) -> Result<Vec<ComposioRow>, Report> {
        Ok(self
            .repo
            .list(user)
            .await?
            .into_iter()
            .filter(|row| row.app_slug == slug)
            .collect())
    }

    /// The slug the user's connection to `configured` is kept under: the
    /// row an earlier connect under the same auth config (or to the same
    /// app) left, so a reconnect replaces it; else the app's id.
    async fn slug_for(
        &self,
        user: &MacroUserIdStr<'static>,
        configured: &ComposioApp,
    ) -> Result<String, Report> {
        let rows = self.repo.list(user).await?;
        Ok(rows
            .iter()
            .find(|row| row.auth_config_id == configured.auth_config_id.as_str())
            .or_else(|| {
                rows.iter()
                    .find(|row| row.app_slug == configured.app.as_str())
            })
            .map_or_else(
                || configured.app.as_str().to_owned(),
                |row| row.app_slug.clone(),
            ))
    }

    /// Delete an account at Composio and end its cached session.
    async fn delete_at_composio(&self, account: &str) -> Result<(), Report> {
        let id = ComposioId::parse(account)?;
        if let Some(session) = self.sessions.take(&id) {
            self.vendor.end_tool_session(&session.session_id).await;
        }
        self.vendor.delete_account(&id).await
    }

    /// Record the account the user's latest connect link for `toolkit`
    /// made.
    ///
    /// Nothing the browser reports is trusted: Composio lists the active
    /// accounts of this user under the app's auth config, and only the one
    /// the link made (or, when Composio named none, the newest made since
    /// the link was asked for) is stored and turned on. An older account,
    /// left by a remove that couldn't delete it or by another tab, never
    /// completes the connect: until the link's account is active, this is
    /// not found. Every other active account listed, and the one the row
    /// held before, is deleted at Composio (best effort): none is used.
    #[tracing::instrument(name = "composio.returned", skip(self, user), fields(toolkit = %toolkit), err)]
    async fn returned(
        &self,
        user: &MacroUserIdStr<'static>,
        toolkit: &SourceAppId,
    ) -> Result<Finished, Report> {
        let configured = self.app(toolkit).await?;
        let app = &configured.app;
        let not_found = || refusal(SourceRefusal::NotFound(ConnectorKey::App(app.clone())));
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

        let slug = self.slug_for(user, &configured).await?;
        let row = ComposioRow {
            integration_id: None,
            user: user.clone(),
            app_slug: slug.clone(),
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
        Ok(Finished {
            user: user.clone(),
            key: ConnectorKey::App(ConnectorId::parse(&slug).map_err(Report::new)?),
        })
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for ComposioSource {
    fn info(&self) -> SourceInfo {
        INFO
    }

    /// Composio's toolkits with an enabled auth config; Composio unreadable
    /// is none.
    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        Ok(self.apps.source_apps().await)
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

    /// Composio's hosted connect page, for the toolkit's auth config, for
    /// the account the request names. The app opens it in a tab and polls
    /// [`Finish::Returned`], which accepts only the account this link makes:
    /// the link is kept as the user's latest for the app.
    #[tracing::instrument(name = "composio.connect", skip_all, fields(account_named = tracing::field::Empty), err)]
    async fn connect(&self, request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        let app = match request.target {
            ConnectTarget::App(toolkit) => self.connectable_app(toolkit).await?,
            ConnectTarget::Server(url) => {
                return Err(refusal(SourceRefusal::Unsupported(ConnectorKey::Server(
                    url.clone(),
                ))));
            }
        };
        let user = request.user;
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

    /// Composio's flows end on its hosted page, never on a redirect to
    /// Macro.
    async fn finish(&self, finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        match finish {
            Finish::Redirect { .. } => Ok(None),
            Finish::Returned { user, app } => self.returned(user, app).await.map(Some),
        }
    }

    #[tracing::instrument(name = "composio.update", skip(self, user, change), fields(key = %key), err)]
    async fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        change: &ConnectionChange,
    ) -> Result<(), Report> {
        let slug = slug_of(key)?;
        let changed = match change {
            ConnectionChange::Enabled(enabled) => {
                self.repo.set_enabled(user, &[slug], *enabled).await?
            }
            ConnectionChange::Name(name) => self.repo.rename(user, &[slug], name).await?,
            ConnectionChange::StaticAuth(_) => {
                return Err(refusal(SourceRefusal::Unsupported(key.clone())));
            }
        };
        if changed == 0 {
            return Err(refusal(SourceRefusal::NotFound(key.clone())));
        }

        Ok(())
    }

    /// Delete the user's accounts under `key` at Composio, then the rows.
    /// Best effort, a failure there never strands the row; on account
    /// closure it keeps the rows and fails. Composio dropping its
    /// credentials does not revoke the grant at the vendor, so nothing is
    /// reported about it.
    #[tracing::instrument(name = "composio.remove", skip(self, user), fields(key = %key), err)]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        mode: RemoveMode,
    ) -> Result<Removal, Report> {
        let slug = slug_of(key)?;
        for row in self.held(user, slug).await? {
            let deleted = self.delete_at_composio(&row.connected_account_id).await;
            match (deleted, mode) {
                (Ok(()), _) => {}
                (Err(error), RemoveMode::MustRevoke) => return Err(error),
                (Err(error), RemoveMode::BestEffort) => {
                    tracing::warn!(error = ?error, "failed to delete a Composio account; removing its row anyway");
                }
            }
        }

        self.statuses.forget(user);
        self.repo.delete(user, &[slug]).await?;
        Ok(Removal { revocation: None })
    }
}

/// The users with an enabled row for one of `apps` (Composio toolkits),
/// read from `composio_connections`.
#[async_trait::async_trait]
impl Holders for ComposioSource {
    #[tracing::instrument(name = "composio.holders", skip_all, fields(apps = apps.len()), err)]
    async fn holders(&self, apps: &[SourceAppId]) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let mut slugs = BTreeSet::new();
        for toolkit in apps {
            slugs.extend(self.apps.slugs_of(toolkit).await);
        }
        let slugs: Vec<&str> = slugs.iter().map(String::as_str).collect();
        self.repo.holders(&slugs).await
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
    /// Who serves calls through it: Composio, the source app and the
    /// account.
    fn served_by(&self) -> ServedBy {
        ServedBy::new(
            crate::ID,
            integrations_outbound::served_app(self.toolkit.as_str()),
            ConnectionRef::new(self.target.account.as_str()),
        )
    }

    /// The one unnamed session `server` is.
    fn dialed(&self, server: McpServer) -> Dialed<McpServer> {
        Dialed {
            server: None,
            session: self.served_by().serve(server),
        }
    }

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
    async fn dial(&self) -> Result<Vec<Dialed<McpServer>>, Report> {
        let session = self.session().await?;
        let error = match self.vendor.dial(&session).await {
            Ok(server) => return Ok(vec![self.dialed(server)]),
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
        dialed.map(|server| vec![self.dialed(server)])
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
            Upstream::new(session.mcp_url, None, headers, self.served_by()).reporting_failures_to(
                UpstreamFailed::new(move || {
                    sessions.forget(&account, &failed);
                }),
            ),
        )
    }
}

#[async_trait::async_trait]
impl ApiConnection for ComposioAppConnection {
    /// The connected account names the credential; Composio's proxy
    /// carries no raw bodies.
    fn traits(&self) -> ApiConnectionTraits<'_> {
        ApiConnectionTraits {
            identity: Some(self.target.account.as_str()),
            downloads: false,
        }
    }

    async fn call(&self, request: ApiRequest) -> ServedResult<ApiResponse> {
        let by = self.served_by();
        match self.vendor.proxy(&self.target, request).await {
            Ok(response) => Ok(by.serve(response)),
            Err(error) => Err(by.serve(error)),
        }
    }

    /// Composio's proxy carries no raw bodies.
    async fn call_bytes(
        &self,
        _request: ApiRequest,
        _limit: u64,
    ) -> ServedResult<ApiBytesResponse> {
        Err(self.served_by().serve(rootcause::report!(
            "this connection cannot download file contents"
        )))
    }
}
