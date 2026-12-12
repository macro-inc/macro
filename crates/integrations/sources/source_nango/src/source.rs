//! Nango Cloud as a [`Source`]: the rows of `nango_connections`, connected
//! through Nango's Connect UI, used through Nango's proxy (API) and agent
//! sessions (MCP).

use crate::api::{NangoClient, ProxyTarget, SessionRefused};
use crate::apps::{NangoAppCatalog, NangoAppMap};
use crate::models::{
    AgentSession, ConnectSession, Integration, IntegrationKey, ListedConnection, NangoApp,
    NangoConnectionId, NangoRow,
};
use crate::repo::NangoRepo;
use chrono::{DateTime, TimeDelta, Utc};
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
use url::Url;

#[cfg(test)]
mod test;

/// The Nango catalog tools each app's agent session pins, by app slug. An
/// app missing here pins none, so its session offers Nango's meta tools.
const PINNED_TOOLS: &str = include_str!("tools.json");

/// How long before an agent session expires it stops being reused, so a
/// session is never handed out about to die mid-conversation.
const SESSION_REFRESH_MARGIN: TimeDelta = TimeDelta::minutes(10);

/// What the Nango source needs from Nango.
///
/// `#[async_trait]` because the source and every connection it hands out
/// share one `Arc<dyn NangoVendor>`.
#[async_trait::async_trait]
pub trait NangoVendor: Send + Sync {
    /// The environment's integrations.
    async fn integrations(&self) -> Result<Vec<Integration>, Report>;

    /// `provider`'s proxy base URL, when it has one Macro can use.
    async fn provider_base(&self, provider: &str) -> Result<Option<Url>, Report>;

    /// A connect session opening Nango's Connect UI on `app` for `user`.
    async fn connect_session(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &NangoApp,
    ) -> Result<ConnectSession, Report>;

    /// The connections Nango holds for `user` to `app`.
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &NangoApp,
    ) -> Result<Vec<ListedConnection>, Report>;

    /// Delete a connection at Nango; one already gone is not an error.
    async fn delete_connection(
        &self,
        integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
    ) -> Result<(), Report>;

    /// An agent session pinned to a connection, serving `pinned` tools.
    async fn agent_session(
        &self,
        integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
        pinned: &[&str],
    ) -> Result<AgentSession, Report>;

    /// End an agent session, best effort.
    async fn end_agent_session(&self, session_id: &str);

    /// Open an MCP session on an agent session's server.
    async fn dial(&self, session: &AgentSession) -> Result<McpServer, Report>;

    /// Call the app's API through Nango's proxy.
    async fn proxy(&self, target: &ProxyTarget, request: ApiRequest)
    -> Result<ApiResponse, Report>;

    /// [`proxy`](Self::proxy), keeping the body byte for byte up to `limit`.
    async fn proxy_bytes(
        &self,
        target: &ProxyTarget,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse, Report>;
}

#[async_trait::async_trait]
impl NangoVendor for NangoClient {
    async fn integrations(&self) -> Result<Vec<Integration>, Report> {
        self.list_integrations().await
    }

    async fn provider_base(&self, provider: &str) -> Result<Option<Url>, Report> {
        NangoClient::provider_base(self, provider).await
    }

    async fn connect_session(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &NangoApp,
    ) -> Result<ConnectSession, Report> {
        self.create_connect_session(user, app).await
    }

    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &NangoApp,
    ) -> Result<Vec<ListedConnection>, Report> {
        self.list_connections(user, app).await
    }

    async fn delete_connection(
        &self,
        integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
    ) -> Result<(), Report> {
        NangoClient::delete_connection(self, integration_key, connection_id).await
    }

    async fn agent_session(
        &self,
        integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
        pinned: &[&str],
    ) -> Result<AgentSession, Report> {
        self.create_agent_session(integration_key, connection_id, pinned)
            .await
    }

    async fn end_agent_session(&self, session_id: &str) {
        self.delete_agent_session(session_id).await;
    }

    async fn dial(&self, session: &AgentSession) -> Result<McpServer, Report> {
        NangoClient::dial(self, session).await
    }

    async fn proxy(
        &self,
        target: &ProxyTarget,
        request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        NangoClient::proxy(self, target, request).await
    }

    async fn proxy_bytes(
        &self,
        target: &ProxyTarget,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse, Report> {
        NangoClient::proxy_bytes(self, target, request, limit).await
    }
}

/// The agent sessions minted in this process, by connection: reused until
/// shortly before they expire or until one fails to open, so dialing and the egress proxy don't mint
/// one per call. One mint per connection runs at a time, so callers arriving
/// together on a cold cache share one session instead of leaking the rest.
#[derive(Default)]
pub struct SessionCache {
    sessions: Mutex<HashMap<NangoConnectionId, AgentSession>>,
    minting: Mutex<HashMap<NangoConnectionId, Arc<tokio::sync::Mutex<()>>>>,
}

impl SessionCache {
    /// The gate one connection's mints go through.
    fn gate(&self, connection: &NangoConnectionId) -> Arc<tokio::sync::Mutex<()>> {
        self.minting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(connection.clone())
            .or_default()
            .clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<NangoConnectionId, AgentSession>> {
        // A panic while the map was held leaves it whole: every write is one
        // insert or remove.
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The cached session for `connection`, unless it is near its expiry.
    fn fresh(&self, connection: &NangoConnectionId, now: DateTime<Utc>) -> Option<AgentSession> {
        self.lock()
            .get(connection)
            .filter(|session| usable(session, now))
            .cloned()
    }

    /// Cache `session` for `connection`, sweeping out every expired one
    /// and the mint gates of connections with no session left.
    fn keep(&self, connection: NangoConnectionId, session: AgentSession, now: DateTime<Utc>) {
        let mut sessions = self.lock();
        sessions.retain(|_, cached| cached.expires_at > now);
        sessions.insert(connection, session);
        self.minting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|held, gate| sessions.contains_key(held) || Arc::strong_count(gate) > 1);
    }

    /// Forget `connection`'s session, answering it so it can be ended.
    fn take(&self, connection: &NangoConnectionId) -> Option<AgentSession> {
        self.lock().remove(connection)
    }

    /// Forget `connection`'s session if it is still `failed`, leaving it to
    /// expire: whoever else holds it (the egress proxy) keeps it until then.
    fn forget(&self, connection: &NangoConnectionId, failed: &AgentSession) {
        let mut sessions = self.lock();
        if sessions
            .get(connection)
            .is_some_and(|cached| cached.session_id == failed.session_id)
        {
            sessions.remove(connection);
        }
    }
}

/// Whether `session` may still be handed out at `now`.
fn usable(session: &AgentSession, now: DateTime<Utc>) -> bool {
    session.expires_at - SESSION_REFRESH_MARGIN > now
}

/// Nango's id in `sources.id`.
pub const ID: SourceId = SourceId::new("nango");

/// What Nango declares about itself: a third party holding the grants, its
/// proxy naming the account and carrying raw bodies.
pub const INFO: SourceInfo = SourceInfo {
    id: ID,
    provider: Provider {
        key: "nango",
        name: "Nango",
        third_party: true,
    },
    api: ApiTraits {
        names_account: true,
        downloads: true,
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

/// The key a refusal about the source app `app` names.
fn app_key(app: &SourceAppId) -> Report {
    match ConnectorId::parse(app.as_str()) {
        Ok(id) => refusal(SourceRefusal::Unsupported(ConnectorKey::App(id))),
        Err(_) => rootcause::report!("Nango has no integration `{app}`").into_dynamic(),
    }
}

/// Nango as a [`Source`].
pub struct NangoSource {
    vendor: Arc<dyn NangoVendor>,
    repo: NangoRepo,
    apps: Arc<NangoAppCatalog>,
    pinned: Arc<HashMap<ConnectorId, Vec<String>>>,
    sessions: Arc<SessionCache>,
}

impl NangoSource {
    /// A source over `vendor` and `repo`, serving the apps of Nango's
    /// integrations (`apps`). Built once per process: the agent session cache
    /// lives here.
    pub fn new(
        vendor: Arc<dyn NangoVendor>,
        repo: NangoRepo,
        apps: Arc<NangoAppCatalog>,
    ) -> Result<Self, Report> {
        let tools: HashMap<String, Vec<String>> =
            serde_json::from_str(PINNED_TOOLS).map_err(Report::new)?;
        let pinned = tools
            .into_iter()
            .map(|(slug, tools)| Ok((ConnectorId::parse(&slug).map_err(Report::new)?, tools)))
            .collect::<Result<_, Report>>()?;

        Ok(Self {
            vendor,
            repo,
            apps,
            pinned: Arc::new(pinned),
            sessions: Arc::default(),
        })
    }

    /// The integration `app` names (a Nango integration key), or the
    /// refusal when Nango has no such integration now.
    async fn app(&self, app: &SourceAppId) -> Result<NangoApp, Report> {
        self.apps.by_key(app).await.ok_or_else(|| app_key(app))
    }

    /// `row` as a connection, to the integration it was made under. One to
    /// an integration Nango no longer has provides nothing, but is still
    /// listed, so closing the account deletes it at Nango.
    fn connection(
        &self,
        row: NangoRow,
        apps: &NangoAppMap,
    ) -> Result<SourceConnection<McpServer>, Report> {
        let app = ConnectorId::parse(&row.app_slug).map_err(Report::new)?;
        // The row's own integration, so a renamed integration never breaks
        // a connection made under the old one.
        let integration_key = IntegrationKey::parse(&row.integration_key)?;
        let connection_id = NangoConnectionId::parse(&row.connection_id)?;
        let configured = apps
            .values()
            .find(|configured| configured.integration_key.as_str() == row.integration_key)
            .or_else(|| apps.get(&app));
        let connection = configured.map(|configured| {
            Arc::new(NangoAppConnection {
                vendor: self.vendor.clone(),
                sessions: self.sessions.clone(),
                pinned: self.pinned.get(&app).cloned().unwrap_or_default(),
                target: ProxyTarget {
                    app: app.clone(),
                    integration_key,
                    connection_id: connection_id.clone(),
                    api_base: configured.api_base.clone(),
                },
            })
        });

        Ok(SourceConnection {
            integration: None,
            id: ConnectionRef::new(connection_id.as_str()),
            key: ConnectorKey::App(app),
            apps: SourceAppId::parse(&row.integration_key)
                .into_iter()
                .collect(),
            name: row.server_name,
            icon: None,
            enabled: row.enabled,
            // Nango refreshes its grants itself; a dead one shows when a
            // call is refused (no webhook yet).
            grant: GrantState::Working,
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
    ) -> Result<Vec<NangoRow>, Report> {
        Ok(self
            .repo
            .list(user)
            .await?
            .into_iter()
            .filter(|row| row.app_slug == slug)
            .collect())
    }

    /// The slug the user's connection to `configured` is kept under: the
    /// row an earlier connect to the same integration (or app) left, so a
    /// reconnect replaces it; else the app's id.
    async fn slug_for(
        &self,
        user: &MacroUserIdStr<'static>,
        configured: &NangoApp,
    ) -> Result<String, Report> {
        let rows = self.repo.list(user).await?;
        Ok(rows
            .iter()
            .find(|row| row.integration_key == configured.integration_key.as_str())
            .or_else(|| {
                rows.iter()
                    .find(|row| row.app_slug == configured.app.as_str())
            })
            .map_or_else(
                || configured.app.as_str().to_owned(),
                |row| row.app_slug.clone(),
            ))
    }

    /// Delete a connection at Nango and end its cached session.
    async fn delete_at_nango(
        &self,
        integration_key: &str,
        connection_id: &str,
    ) -> Result<(), Report> {
        let key = IntegrationKey::parse(integration_key)?;
        let id = NangoConnectionId::parse(connection_id)?;
        if let Some(session) = self.sessions.take(&id) {
            self.vendor.end_agent_session(&session.session_id).await;
        }
        self.vendor.delete_connection(&key, &id).await
    }

    /// Record the connection Nango holds for the user to `app`.
    ///
    /// Nothing the browser reports is trusted: Nango lists the connections
    /// tagged with this user and app, and the newest is stored and turned
    /// on. Every other one listed, and the one the row held before, is
    /// deleted at Nango (best effort): each is billed, and none is used.
    #[tracing::instrument(name = "nango.returned", skip(self, user), fields(app = %app), err)]
    async fn returned(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &SourceAppId,
    ) -> Result<Finished, Report> {
        let configured = self.app(app).await?;
        let listed = self.vendor.connections(user, &configured).await?;
        let newest = listed
            .iter()
            .max_by_key(|connection| connection.created)
            .ok_or_else(|| {
                refusal(SourceRefusal::NotFound(ConnectorKey::App(
                    configured.app.clone(),
                )))
            })?;
        NangoConnectionId::parse(&newest.connection_id)?;

        let slug = self.slug_for(user, &configured).await?;
        let before = self.held(user, &slug).await?;
        let row = NangoRow {
            user: user.clone(),
            app_slug: slug.clone(),
            server_name: configured.name.clone(),
            integration_key: newest.provider_config_key.clone(),
            connection_id: newest.connection_id.clone(),
            enabled: true,
        };
        let replaced = self.repo.upsert(&row).await?;

        // Clean-up after the new row is stored, so a failure here never
        // loses the connection.
        let mut stale: Vec<(String, String)> = listed
            .iter()
            .filter(|connection| connection.connection_id != newest.connection_id)
            .map(|connection| {
                (
                    connection.provider_config_key.clone(),
                    connection.connection_id.clone(),
                )
            })
            .collect();
        if let Some(replaced) = replaced
            && !stale.iter().any(|(_, id)| *id == replaced)
        {
            let key = before
                .iter()
                .find(|held| held.connection_id == replaced)
                .map_or_else(
                    || configured.integration_key.as_str().to_owned(),
                    |held| held.integration_key.clone(),
                );
            stale.push((key, replaced));
        }
        for (key, id) in stale {
            let _ = self
                .delete_at_nango(&key, &id)
                .await
                .inspect_err(|error| tracing::warn!(error = ?error, "could not delete a replaced Nango connection"));
        }

        Ok(Finished {
            user: user.clone(),
            key: ConnectorKey::App(ConnectorId::parse(&slug).map_err(Report::new)?),
        })
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for NangoSource {
    fn info(&self) -> SourceInfo {
        INFO
    }

    /// Nango's integrations, by key; Nango unreadable is none.
    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        Ok(self.apps.source_apps().await)
    }

    #[tracing::instrument(name = "nango.connections", skip_all, err)]
    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<SourceConnection<McpServer>>, Report> {
        let rows = self.repo.list(user).await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let apps = self.apps.apps().await;

        // A malformed row cannot be any app; skip it rather than fail every
        // other connection.
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                self.connection(row, &apps)
                    .inspect_err(
                        |error| tracing::warn!(error = ?error, "skipping a malformed Nango row"),
                    )
                    .ok()
            })
            .collect())
    }

    /// Nango's Connect UI, limited to the app's integration, for the account
    /// the request names.
    #[tracing::instrument(name = "nango.connect", skip_all, err)]
    async fn connect(&self, request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        let app = match request.target {
            ConnectTarget::App(app) => self.app(app).await?,
            ConnectTarget::Server(url) => {
                return Err(refusal(SourceRefusal::Unsupported(ConnectorKey::Server(
                    url.clone(),
                ))));
            }
        };
        let session = self.vendor.connect_session(request.user, &app).await?;

        Ok(ConnectStep::NangoConnect {
            token: session.token,
            expires_at: session.expires_at,
            link: session.connect_link,
        })
    }

    /// Nango's flows end in its Connect UI, never on a redirect to Macro.
    async fn finish(&self, finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        match finish {
            Finish::Redirect { .. } => Ok(None),
            Finish::Returned { user, app } => self.returned(user, app).await.map(Some),
        }
    }

    #[tracing::instrument(name = "nango.update", skip(self, user, change), fields(key = %key), err)]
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

    /// Delete the user's connections under `key` at Nango, then the rows.
    /// Best effort, a failure there never strands the row; on account
    /// closure it keeps the rows and fails. Nango dropping its credentials
    /// does not revoke the grant at the vendor, so nothing is reported
    /// about it.
    #[tracing::instrument(name = "nango.remove", skip(self, user), fields(key = %key), err)]
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        mode: RemoveMode,
    ) -> Result<Removal, Report> {
        let slug = slug_of(key)?;
        for row in self.held(user, slug).await? {
            let deleted = self
                .delete_at_nango(&row.integration_key, &row.connection_id)
                .await;
            match (deleted, mode) {
                (Ok(()), _) => {}
                (Err(error), RemoveMode::MustRevoke) => return Err(error),
                (Err(error), RemoveMode::BestEffort) => {
                    tracing::warn!(error = ?error, "failed to delete a Nango connection; removing its row anyway");
                }
            }
        }

        self.repo.delete(user, &[slug]).await?;
        Ok(Removal { revocation: None })
    }
}

/// The users with an enabled row made under one of `apps` (Nango
/// integration keys), read from `nango_connections`.
#[async_trait::async_trait]
impl Holders for NangoSource {
    #[tracing::instrument(name = "nango.holders", skip_all, fields(apps = apps.len()), err)]
    async fn holders(&self, apps: &[SourceAppId]) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let mut slugs = BTreeSet::new();
        for app in apps {
            slugs.extend(self.apps.slugs_of(app).await);
        }
        let slugs: Vec<&str> = slugs.iter().map(String::as_str).collect();
        self.repo.holders(&slugs).await
    }
}

/// One Nango connection, used for MCP (an agent session) and for its app's
/// API (the proxy).
struct NangoAppConnection {
    vendor: Arc<dyn NangoVendor>,
    sessions: Arc<SessionCache>,
    pinned: Vec<String>,
    target: ProxyTarget,
}

impl NangoAppConnection {
    /// Who serves calls through it: Nango, the source app and the
    /// connection.
    fn served_by(&self) -> ServedBy {
        ServedBy::new(
            crate::ID,
            integrations_outbound::served_app(self.target.integration_key.as_str()),
            ConnectionRef::new(self.target.connection_id.as_str()),
        )
    }

    /// The one unnamed session `server` is.
    fn dialed(&self, server: McpServer) -> Dialed<McpServer> {
        Dialed {
            server: None,
            session: self.served_by().serve(server),
        }
    }

    /// The cached agent session, or a new one, minted once however many
    /// callers ask at the same time.
    async fn session(&self) -> Result<AgentSession, Report> {
        let connection = &self.target.connection_id;
        if let Some(session) = self.sessions.fresh(connection, Utc::now()) {
            return Ok(session);
        }

        let gate = self.sessions.gate(connection);
        let _minting = gate.lock().await;
        // Another caller may have minted while this one waited.
        match self.sessions.fresh(connection, Utc::now()) {
            Some(session) => Ok(session),
            None => self.mint().await,
        }
    }

    /// A new agent session, cached for the next caller.
    async fn mint(&self) -> Result<AgentSession, Report> {
        let pinned: Vec<&str> = self.pinned.iter().map(String::as_str).collect();
        let session = self
            .vendor
            .agent_session(
                &self.target.integration_key,
                &self.target.connection_id,
                &pinned,
            )
            .await?;
        self.sessions.keep(
            self.target.connection_id.clone(),
            session.clone(),
            Utc::now(),
        );
        Ok(session)
    }
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for NangoAppConnection {
    /// The session's server. A session whose handshake fails in any way
    /// (refused with 401 or 403, a 5xx, a transport error) is dropped from
    /// the cache, so the next call mints a fresh one instead of reusing a
    /// broken session until it expires. It is forgotten, never ended: the
    /// egress proxy may still hold it. Only a refusal, which says the
    /// session itself is dead, is retried at once on a new session; any
    /// other failure is returned, so an outage at Nango costs one mint per
    /// call, not two.
    async fn dial(&self) -> Result<Vec<Dialed<McpServer>>, Report> {
        let session = self.session().await?;
        let error = match self.vendor.dial(&session).await {
            Ok(server) => return Ok(vec![self.dialed(server)]),
            Err(error) => error,
        };
        self.sessions.forget(&self.target.connection_id, &session);
        if error.downcast_current_context::<SessionRefused>().is_none() {
            tracing::warn!(error = ?error, "a Nango agent session failed to open; dropped it");
            return Err(error);
        }

        tracing::warn!("Nango refused a cached agent session; minting another");
        let session = self.session().await?;
        let dialed = self.vendor.dial(&session).await;
        if dialed.is_err() {
            self.sessions.forget(&self.target.connection_id, &session);
        }
        dialed.map(|server| vec![self.dialed(server)])
    }

    /// The session's server, for the egress proxy. A call through it that
    /// fails (401 or 403, a 5xx, no answer) forgets the session, as a failed
    /// [`dial`](Self::dial) does, so the next request mints a fresh one.
    async fn upstream(&self) -> Result<Upstream, Report> {
        let session = self.session().await?;
        let sessions = Arc::clone(&self.sessions);
        let connection = self.target.connection_id.clone();
        let failed = session.clone();
        Ok(Upstream::new(
            session.mcp_url,
            Some(session.session_token),
            http::HeaderMap::new(),
            self.served_by(),
        )
        .reporting_failures_to(UpstreamFailed::new(move || {
            sessions.forget(&connection, &failed);
        })))
    }
}

#[async_trait::async_trait]
impl ApiConnection for NangoAppConnection {
    /// The connection id names the credential; Nango's proxy carries raw
    /// bodies.
    fn traits(&self) -> ApiConnectionTraits<'_> {
        ApiConnectionTraits {
            identity: Some(self.target.connection_id.as_str()),
            downloads: true,
        }
    }

    async fn call(&self, request: ApiRequest) -> ServedResult<ApiResponse> {
        let by = self.served_by();
        match self.vendor.proxy(&self.target, request).await {
            Ok(response) => Ok(by.serve(response)),
            Err(error) => Err(by.serve(error)),
        }
    }

    async fn call_bytes(&self, request: ApiRequest, limit: u64) -> ServedResult<ApiBytesResponse> {
        let by = self.served_by();
        match self.vendor.proxy_bytes(&self.target, request, limit).await {
            Ok(response) => Ok(by.serve(response)),
            Err(error) => Err(by.serve(error)),
        }
    }
}
