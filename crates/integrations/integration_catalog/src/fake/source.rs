//! In-memory sources: one shared table of rows that every fake source reads
//! its own rows from, as the real sources share Macro's database.

use integrations_core::models::{
    AddedBy, ApiBytesResponse, ApiRequest, ApiResponse, ConnectStep, ConnectingFor, ConnectorId,
    ConnectorKey, ServerUrl, Upstream, UpstreamFailed,
};
use integrations_core::ports::{GrantState, SourceRefusal};
use integrations_core::served::{ConnectionRef, ServedBy, ServedResult};
use integrations_core::serving::{EndpointName, SourceApp, SourceAppId};
use integrations_core::source::{
    ApiConnection, ApiConnectionTraits, ApiTraits, ConnectRequest, ConnectTarget, ConnectionChange,
    Dialed, Finish, Finished, Holders, McpConnection, Provider, Removal, RemoveMode,
    ServerDirectory, Source, SourceConnection, SourceId, SourceInfo,
};
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rmcp::ServiceExt as _;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use upstream_error::{UpstreamError, UpstreamFailure};

/// The page the fake GitHub link source answers a connect with.
pub const FAKE_GITHUB_LINK_PAGE: &str = "https://app.fake.test/app/connect/github";

/// Bytes buffered each way between a fake MCP server and its client.
const SESSION_BUFFER: usize = 64 * 1024;

/// The account a fake connection's credential is for unless set.
pub(crate) const DEFAULT_ACCOUNT: &str = "fake";

/// The provider a fake outage names.
const FAKE_UPSTREAM: &str = "Fake";

/// One stored connection.
#[derive(Clone, Debug)]
pub(crate) struct FakeRow {
    pub(crate) user: MacroUserIdStr<'static>,
    pub(crate) source: SourceId,
    pub(crate) key: ConnectorKey,
    /// The source apps it connects; none for a server added by URL.
    pub(crate) apps: Vec<SourceAppId>,
    pub(crate) name: String,
    pub(crate) enabled: bool,
    pub(crate) grant: GrantState,
    /// Whether the row gives API access, as its source would for its app.
    pub(crate) api: bool,
    /// The tools its MCP server lists.
    pub(crate) tools: Vec<String>,
    /// The MCP servers it reaches when more than one (a provider with
    /// several endpoints), each listing `tools`.
    pub(crate) servers: Vec<String>,
    /// What every API call through it answers once `in_turn` is empty.
    pub(crate) response: (http::StatusCode, String),
    /// Answers given one per API call, in order, before `response`.
    pub(crate) in_turn: Arc<Mutex<VecDeque<ApiBytesResponse>>>,
    /// Answers each API call from the call itself once `in_turn` is empty,
    /// before `response`.
    pub(crate) responder: Option<Responder>,
    /// The vendor account its credential is for, as its identity reports
    /// it.
    pub(crate) account: String,
    /// Whether its identity names `account` at all.
    pub(crate) names_account: bool,
    /// Whether its API can carry raw bodies.
    pub(crate) downloads_bytes: bool,
    /// For a source caching a session per connection, how many sessions it
    /// has dropped after a failure: its upstream's bearer is
    /// `fake-session-<n + 1>`.
    pub(crate) sessions: Option<Arc<AtomicUsize>>,
    /// Static API-key auth when configured on a fake custom server.
    pub(crate) static_auth: Option<integrations_core::models::StaticServerAuth>,
}

/// Answers an API call from what it asks for, as a model of a vendor API.
#[derive(Clone)]
pub struct Responder(pub Arc<dyn Fn(&ApiCall) -> ApiResponse + Send + Sync>);

impl std::fmt::Debug for Responder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Responder")
    }
}

impl FakeRow {
    /// An enabled, authorized row to `apps` with no tools and an API that
    /// answers `200 {}` where `api` is set.
    pub(crate) fn new(
        user: MacroUserIdStr<'static>,
        source: SourceId,
        key: ConnectorKey,
        apps: Vec<SourceAppId>,
        api: bool,
    ) -> Self {
        Self {
            name: key.to_string(),
            user,
            source,
            key,
            apps,
            enabled: true,
            grant: GrantState::Working,
            api,
            tools: Vec::new(),
            servers: Vec::new(),
            response: (http::StatusCode::OK, "{}".to_owned()),
            in_turn: Arc::default(),
            responder: None,
            account: DEFAULT_ACCOUNT.to_owned(),
            names_account: true,
            downloads_bytes: true,
            sessions: None,
            static_auth: None,
        }
    }
}

/// One API call a fake connection received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiCall {
    /// The app or server it went to.
    pub key: ConnectorKey,
    /// The request's method.
    pub method: http::Method,
    /// The request's URL.
    pub url: String,
    /// The request's headers.
    pub headers: http::HeaderMap,
    /// The request's JSON body.
    pub body: Option<serde_json::Value>,
}

/// The rows every fake source reads, and the API calls they received.
#[derive(Default)]
pub(crate) struct FakeStore {
    pub(crate) rows: Vec<FakeRow>,
    pub(crate) api_calls: Vec<ApiCall>,
    /// Users whose connections no source can list, as when a store is down.
    pub(crate) unreachable: Vec<MacroUserIdStr<'static>>,
    /// Sources whose vendor is down: connecting fails as an outage.
    pub(crate) down: Vec<SourceId>,
    /// Apps whose connect fails, and how.
    pub(crate) connect_failures: HashMap<ConnectorId, super::FakeConnectFailure>,
    /// Every source asked for its holders, in order.
    pub(crate) holder_asks: Vec<SourceId>,
}

/// The shared table.
pub(crate) type SharedStore = Arc<Mutex<FakeStore>>;

pub(crate) fn lock(store: &SharedStore) -> MutexGuard<'_, FakeStore> {
    store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One app a fake source lists.
#[derive(Clone, Debug)]
pub(crate) struct FakeApp {
    /// Whether it has an API endpoint besides MCP.
    pub(crate) api: bool,
    /// Whether it is connected by an account link, for the signed-in
    /// person only, on a link page (GitHub).
    pub(crate) link: bool,
    /// The vendor server it is at, for a source of vendor servers.
    pub(crate) server: Option<ServerUrl>,
}

/// A source over the shared table.
pub(crate) struct FakeSource {
    pub(crate) info: SourceInfo,
    pub(crate) store: SharedStore,
    /// The apps its catalog lists, by its own ids.
    pub(crate) apps: BTreeMap<SourceAppId, FakeApp>,
}

/// What the fake says about a source of `id`.
pub(crate) fn info(
    id: SourceId,
    name: &'static str,
    third_party: bool,
    api: ApiTraits,
) -> SourceInfo {
    SourceInfo {
        id,
        provider: Provider {
            key: provider_key(id),
            name,
            third_party,
        },
        api,
    }
}

/// The wire key a real source of `id` declares: Macro Connect's is
/// `macro`, as is Macro's native one; every other source's is its id.
fn provider_key(id: SourceId) -> &'static str {
    match id.as_str() {
        "macro_connect" | "native" => "macro",
        other => other,
    }
}

impl FakeSource {
    fn connection(&self, row: &FakeRow) -> SourceConnection<McpServer> {
        let by = fake_served_by(row.source, &row.user, &row.key, row.apps.first());
        let api: Option<Arc<dyn ApiConnection>> = row.api.then(|| {
            Arc::new(FakeApi {
                key: row.key.clone(),
                by: by.clone(),
                response: row.response.clone(),
                in_turn: row.in_turn.clone(),
                responder: row.responder.clone(),
                account: row.names_account.then(|| row.account.clone()),
                downloads: row.downloads_bytes,
                store: self.store.clone(),
            }) as Arc<dyn ApiConnection>
        });

        let auth = if row.apps.is_empty() && matches!(row.key, ConnectorKey::Server(_)) {
            Some(match &row.static_auth {
                Some(static_auth) => static_auth.metadata(),
                None => integrations_core::models::ServerAuth::OAuth,
            })
        } else {
            None
        };

        SourceConnection {
            integration: None,
            id: by.connection.clone(),
            key: row.key.clone(),
            apps: row.apps.clone(),
            name: row.name.clone(),
            icon: None,
            enabled: row.enabled,
            grant: row.grant,
            auth,
            mcp: Some(Arc::new(FakeMcp {
                by,
                name: row.name.clone(),
                tools: row.tools.clone(),
                servers: row.servers.clone(),
                sessions: row.sessions.clone(),
            })),
            api,
        }
    }

    fn is_mine(&self, row: &FakeRow, user: &MacroUserIdStr<'static>) -> bool {
        row.source == self.info.id && row.user == *user
    }

    fn not_found(key: &ConnectorKey) -> rootcause::Report {
        rootcause::Report::new(SourceRefusal::NotFound(key.clone())).into_dynamic()
    }

    /// An outage when this source's vendor is down, as a real source
    /// reports one.
    fn reachable(&self) -> Result<(), rootcause::Report> {
        if !lock(&self.store).down.contains(&self.info.id) {
            return Ok(());
        }
        let outage = UpstreamError {
            service: FAKE_UPSTREAM,
            failure: UpstreamFailure::Unavailable,
        };

        Err(rootcause::report!("the provider answered 503")
            .context(outage)
            .into_dynamic())
    }

    /// The Macro key a source app is stored under here.
    fn key_of(&self, app: &SourceAppId) -> ConnectorKey {
        ConnectorKey::App(
            ConnectorId::parse(app.as_str().split('/').next().unwrap_or_default())
                .unwrap_or_else(|error| panic!("fake set-up: {error}")),
        )
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for FakeSource {
    fn info(&self) -> SourceInfo {
        self.info
    }

    async fn apps(&self) -> Result<Vec<SourceApp>, rootcause::Report> {
        Ok(self
            .apps
            .iter()
            .map(|(id, app)| {
                let mut endpoints = vec![EndpointName::mcp()];
                if app.api {
                    endpoints.push(EndpointName::api());
                }
                SourceApp::new(
                    id.clone(),
                    endpoints,
                    integrations_core::serving::fixture::icon(id.as_str()),
                )
            })
            .collect())
    }

    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<SourceConnection<McpServer>>, rootcause::Report> {
        let store = lock(&self.store);
        if store.unreachable.contains(user) {
            return Err(rootcause::report!("the store is down"));
        }

        Ok(store
            .rows
            .iter()
            .filter(|row| self.is_mine(row, user))
            .map(|row| self.connection(row))
            .collect())
    }

    async fn connect(&self, request: ConnectRequest<'_>) -> Result<ConnectStep, rootcause::Report> {
        self.reachable()?;
        let key = match request.target {
            ConnectTarget::App(app) => {
                let key = self.key_of(app);
                if let ConnectorKey::App(slug) = &key
                    && let Some(failure) = lock(&self.store).connect_failures.get(slug).copied()
                {
                    return Err(connect_failure(failure));
                }
                let Some(listed) = self.apps.get(app) else {
                    return Err(
                        rootcause::Report::new(SourceRefusal::Unsupported(key)).into_dynamic()
                    );
                };
                // The account link opens the app's link page for whoever is
                // signed in, so it can't connect a managed account.
                if listed.link {
                    if request.connecting == ConnectingFor::ManagedAccount {
                        return Err(rootcause::Report::new(SourceRefusal::SignedInAccountOnly)
                            .into_dynamic());
                    }
                    let page = url::Url::parse(FAKE_GITHUB_LINK_PAGE)
                        .map_err(|error| rootcause::report!("{error}"))?;
                    return Ok(ConnectStep::OpenUrl(page));
                }
                // A vendor server is signed in to at its address.
                match &listed.server {
                    Some(server) => ConnectorKey::Server(server.clone()),
                    None => key,
                }
            }
            ConnectTarget::Server(url) => ConnectorKey::Server(url.clone()),
        };
        let mut url = url::Url::parse("https://connect.fake.test/")
            .map_err(|error| rootcause::report!("{error}"))?;
        url.query_pairs_mut()
            .append_pair("source", self.info.id.as_str())
            .append_pair("key", &key.to_string());

        Ok(ConnectStep::OpenUrl(url))
    }

    /// A hosted dialog's return stores the connection; the fake starts no
    /// redirect flows.
    async fn finish(&self, finish: Finish<'_>) -> Result<Option<Finished>, rootcause::Report> {
        let Finish::Returned { user, app } = finish else {
            return Ok(None);
        };
        self.reachable()?;
        let key = self.key_of(app);
        let Some(listed) = self.apps.get(app) else {
            return Err(rootcause::Report::new(SourceRefusal::Unsupported(key)).into_dynamic());
        };
        let mut store = lock(&self.store);
        store
            .rows
            .retain(|row| !(self.is_mine(row, user) && row.key == key));
        let row = FakeRow::new(
            user.clone(),
            self.info.id,
            key.clone(),
            vec![app.clone()],
            listed.api,
        );
        store.rows.push(row);

        Ok(Some(Finished {
            user: user.clone(),
            key,
        }))
    }

    async fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        change: &ConnectionChange,
    ) -> Result<(), rootcause::Report> {
        let mut store = lock(&self.store);
        let row = store
            .rows
            .iter_mut()
            .find(|row| self.is_mine(row, user) && row.key == *key)
            .ok_or_else(|| Self::not_found(key))?;
        match change {
            ConnectionChange::Enabled(enabled) => row.enabled = *enabled,
            ConnectionChange::Name(name) => row.name.clone_from(name),
            ConnectionChange::StaticAuth(static_auth) => {
                if !matches!(row.key, ConnectorKey::Server(_)) || !row.apps.is_empty() {
                    return Err(
                        rootcause::Report::new(SourceRefusal::Unsupported(key.clone()))
                            .into_dynamic(),
                    );
                }
                row.static_auth = static_auth.clone();
                if row.static_auth.is_some() {
                    row.grant = GrantState::Working;
                }
            }
        }

        Ok(())
    }

    /// Removing is deleting the row: the fake holds no vendor grant.
    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        _mode: RemoveMode,
    ) -> Result<Removal, rootcause::Report> {
        let mut store = lock(&self.store);
        let before = store.rows.len();
        store
            .rows
            .retain(|row| !(self.is_mine(row, user) && row.key == *key));
        if store.rows.len() == before {
            return Err(Self::not_found(key));
        }

        Ok(Removal { revocation: None })
    }
}

#[async_trait::async_trait]
impl Holders for FakeSource {
    async fn holders(
        &self,
        apps: &[SourceAppId],
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
        let mut store = lock(&self.store);
        store.holder_asks.push(self.info.id);

        Ok(store
            .rows
            .iter()
            .filter(|row| row.source == self.info.id && row.enabled)
            .filter(|row| row.apps.iter().any(|app| apps.contains(app)))
            .map(|row| row.user.clone())
            .collect())
    }
}

#[async_trait::async_trait]
impl ServerDirectory<McpServer> for FakeSource {
    async fn add_server(
        &self,
        user: &MacroUserIdStr<'static>,
        url: &ServerUrl,
        name: &str,
        added_by: AddedBy,
        static_auth: Option<integrations_core::models::StaticServerAuth>,
    ) -> Result<SourceConnection<McpServer>, rootcause::Report> {
        if added_by == AddedBy::Agent && !url.as_str().starts_with("https://") {
            return Err(
                rootcause::Report::new(SourceRefusal::NonPublic(url.clone())).into_dynamic(),
            );
        }

        // A server at a vendor server's address is that app.
        let apps: Vec<_> = self
            .apps
            .iter()
            .filter(|(_, app)| app.server.as_ref() == Some(url))
            .map(|(id, _)| id.clone())
            .collect();
        if !apps.is_empty() && static_auth.is_some() {
            return Err(rootcause::Report::new(SourceRefusal::InvalidServerAuth(
                integrations_core::models::InvalidServerAuth::UnsupportedForApp,
            ))
            .into_dynamic());
        }

        let key = ConnectorKey::Server(url.clone());
        let mut store = lock(&self.store);
        if let Some(row) = store
            .rows
            .iter_mut()
            .find(|row| self.is_mine(row, user) && row.key == key)
        {
            if let Some(auth) = static_auth {
                row.name = name.to_owned();
                row.static_auth = Some(auth);
                row.grant = GrantState::Working;
                row.enabled = true;
            }
            let updated = row.clone();
            return Ok(self.connection(&updated));
        }

        let mut row = FakeRow::new(user.clone(), self.info.id, key, apps, false);
        row.name = name.to_owned();
        row.grant = if static_auth.is_some() {
            GrantState::Working
        } else {
            GrantState::Missing
        };
        row.static_auth = static_auth;
        store.rows.push(row.clone());

        Ok(self.connection(&row))
    }
}

/// An MCP connection that dials an in-process server listing its tools.
struct FakeMcp {
    by: ServedBy,
    name: String,
    tools: Vec<String>,
    servers: Vec<String>,
    /// See [`FakeRow::sessions`].
    sessions: Option<Arc<AtomicUsize>>,
}

impl FakeMcp {
    async fn open(&self, name: String) -> Result<McpServer, rootcause::Report> {
        let (server_side, client_side) = tokio::io::duplex(SESSION_BUFFER);
        let server = FakeServer {
            name,
            tools: self.tools.clone(),
        };
        tokio::spawn(async move {
            if let Ok(running) = server.serve(server_side).await {
                let _ = running.waiting().await;
            }
        });

        mcp_toolset::client_info()
            .serve(client_side)
            .await
            .map_err(|error| rootcause::report!("fake MCP handshake failed: {error}"))
    }
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for FakeMcp {
    async fn dial(&self) -> Result<Vec<Dialed<McpServer>>, rootcause::Report> {
        if self.servers.len() <= 1 {
            let session = self.open(self.name.clone()).await?;
            return Ok(vec![Dialed {
                server: None,
                session: self.by.clone().serve(session),
            }]);
        }
        let mut sessions = Vec::new();
        for server in &self.servers {
            let session = self.open(format!("{} {server}", self.name)).await?;
            sessions.push(Dialed {
                server: Some(
                    EndpointName::parse(server)
                        .map_err(|error| rootcause::report!("fake set-up: {error}"))?,
                ),
                session: self.by.clone().serve(session),
            });
        }
        Ok(sessions)
    }

    async fn upstream(&self) -> Result<Upstream, rootcause::Report> {
        let mut url = url::Url::parse("https://upstream.fake.test/mcp")
            .map_err(|error| rootcause::report!("{error}"))?;
        url.query_pairs_mut().append_pair("server", &self.name);
        let headers = http::HeaderMap::new();

        let Some(dropped) = &self.sessions else {
            return Ok(Upstream::new(
                url,
                Some("fake-token".to_owned()),
                headers,
                self.by.clone(),
            ));
        };
        let held = dropped.load(Ordering::SeqCst);
        let dropped = Arc::clone(dropped);
        Ok(Upstream::new(
            url,
            Some(format!("fake-session-{}", held + 1)),
            headers,
            self.by.clone(),
        )
        .reporting_failures_to(UpstreamFailed::new(move || {
            // Only the session still held is dropped, once.
            let _ = dropped.compare_exchange(held, held + 1, Ordering::SeqCst, Ordering::SeqCst);
        })))
    }
}

/// Lists its tools; each answers `<server>:<tool>`.
#[derive(Clone)]
struct FakeServer {
    name: String,
    tools: Vec<String>,
}

impl rmcp::ServerHandler for FakeServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(
            self.tools
                .iter()
                .map(|tool| {
                    Tool::new(
                        tool.clone(),
                        format!("{tool} on {}", self.name),
                        Arc::new(serde_json::Map::new()),
                    )
                })
                .collect(),
        ))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let answer = format!("{}:{}", self.name, request.name);

        Ok(CallToolResult::success(vec![ContentBlock::text(answer)]).into())
    }
}

/// An API connection that records each call and answers with the next
/// queued response, else its responder, else the same way every time.
struct FakeApi {
    key: ConnectorKey,
    by: ServedBy,
    response: (http::StatusCode, String),
    in_turn: Arc<Mutex<VecDeque<ApiBytesResponse>>>,
    responder: Option<Responder>,
    account: Option<String>,
    downloads: bool,
    store: SharedStore,
}

impl FakeApi {
    fn answer(&self, request: ApiRequest) -> ApiBytesResponse {
        let call = ApiCall {
            key: self.key.clone(),
            method: request.method,
            url: request.url,
            headers: request.headers,
            body: request.body,
        };
        lock(&self.store).api_calls.push(call.clone());

        let queued = self
            .in_turn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pop_front();
        if let Some(queued) = queued {
            return queued;
        }
        if let Some(responder) = &self.responder {
            return (responder.0)(&call).into();
        }

        ApiBytesResponse {
            status: self.response.0,
            headers: http::HeaderMap::new(),
            body: self.response.1.clone().into_bytes(),
            over_limit: false,
        }
    }
}

#[async_trait::async_trait]
impl ApiConnection for FakeApi {
    fn traits(&self) -> ApiConnectionTraits<'_> {
        ApiConnectionTraits {
            identity: self.account.as_deref(),
            downloads: self.downloads,
        }
    }

    async fn call(&self, request: ApiRequest) -> ServedResult<ApiResponse> {
        let ApiBytesResponse {
            status,
            headers,
            body,
            ..
        } = self.answer(request);
        let Ok(body) = String::from_utf8(body) else {
            return Err(self.by.clone().serve(rootcause::report!(
                "a text call was answered with non-UTF-8 bytes"
            )));
        };
        Ok(self.by.clone().serve(ApiResponse {
            status,
            headers,
            body,
        }))
    }

    async fn call_bytes(&self, request: ApiRequest, limit: u64) -> ServedResult<ApiBytesResponse> {
        if !self.downloads {
            return Err(self.by.clone().serve(rootcause::report!(
                "this connection cannot download file contents"
            )));
        }
        let mut answer = self.answer(request);
        if answer.body.len() as u64 > limit {
            answer.body.clear();
            answer.over_limit = true;
        }
        Ok(self.by.clone().serve(answer))
    }
}

/// Who serves a fake row: its source, its first source app (a server added
/// by URL: `server`), and a hash of its owner and key, as the custom source
/// records a stored server.
fn fake_served_by(
    source: SourceId,
    user: &MacroUserIdStr<'static>,
    key: &ConnectorKey,
    app: Option<&SourceAppId>,
) -> ServedBy {
    ServedBy::new(
        source,
        app.cloned()
            .unwrap_or_else(|| integrations_outbound::served_app("server")),
        ConnectionRef::of_user_server(user, &key.to_string()),
    )
}

/// `failure` as the connector source reports it.
fn connect_failure(failure: super::FakeConnectFailure) -> rootcause::Report {
    use super::FakeConnectFailure;
    use connector_client::Error;
    use connector_client::wire::OAuthErrorCode;
    source_macro_connect::client_failure(match failure {
        FakeConnectFailure::Unavailable => Error::Unavailable,
        FakeConnectFailure::RateLimited => Error::RateLimited {
            retry_after_secs: 30,
        },
        FakeConnectFailure::Refused => Error::OAuth(OAuthErrorCode::InvalidRequest),
        FakeConnectFailure::Declined => Error::OAuth(OAuthErrorCode::AccessDenied),
    })
}
