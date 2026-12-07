//! In-memory sources: one shared table of rows that every fake source reads
//! its own kind from, as the real sources share their stores.

use connectors_core::catalog::Overlays;
use connectors_core::models::{
    AddedBy, ApiBytesResponse, ApiRequest, ApiResponse, Completed, ConnectCompletion, ConnectStep,
    ConnectSurface, ConnectingFor, ConnectorId, ConnectorKey, Revocation, ServerUrl, Surfaces,
    Upstream,
};
use connectors_core::ports::{
    ApiConnection, GrantState, McpConnection, ServerDirectory, Source, SourceConnection,
    SourceKind, SourceRefusal,
};
use connectors_core::resolve;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rmcp::ServiceExt as _;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

/// The app's GitHub link page, as the fake account link answers a connect.
/// The page the fake GitHub link source answers a connect with.
pub const FAKE_GITHUB_LINK_PAGE: &str = "https://app.fake.test/app/connect/github";

/// Bytes buffered each way between a fake MCP server and its client.
const SESSION_BUFFER: usize = 64 * 1024;

/// The account a fake connection's credential is for unless set.
pub(crate) const DEFAULT_ACCOUNT: &str = "fake";

/// One stored connection.
#[derive(Clone, Debug)]
pub(crate) struct FakeRow {
    pub(crate) user: MacroUserIdStr<'static>,
    pub(crate) source: SourceKind,
    pub(crate) key: ConnectorKey,
    pub(crate) name: String,
    pub(crate) enabled: bool,
    pub(crate) grant: GrantState,
    /// Whether the row gives API access, as its source would for its app.
    pub(crate) api: bool,
    /// The tools its MCP server lists.
    pub(crate) tools: Vec<String>,
    /// What every API call through it answers once `in_turn` is empty.
    pub(crate) response: (http::StatusCode, String),
    /// Answers given one per API call, in order, before `response`.
    pub(crate) in_turn: Arc<Mutex<VecDeque<ApiBytesResponse>>>,
    /// Answers each API call from the call itself once `in_turn` is empty,
    /// before `response`.
    pub(crate) responder: Option<Responder>,
    /// The vendor account its credential is for, as `credential_identity`
    /// reports it.
    pub(crate) account: String,
    /// Whether its API names its vendor account and carries raw bodies, as
    /// the connector service's does; a test turns it off to see a caller
    /// refuse an API that does neither.
    pub(crate) names_account: bool,
    /// The vendor account it is signed in to, as the source labels it.
    pub(crate) account_label: Option<String>,
    /// What removing it does to its grant at the app.
    pub(crate) revocation: Revocation,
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
    /// An enabled, authorized row with no tools and an API that answers
    /// `200 {}` where `api` is set.
    pub(crate) fn new(
        user: MacroUserIdStr<'static>,
        source: SourceKind,
        key: ConnectorKey,
        api: bool,
    ) -> Self {
        Self {
            name: key.to_string(),
            user,
            source,
            key,
            enabled: true,
            grant: GrantState::Working,
            api,
            tools: Vec::new(),
            response: (http::StatusCode::OK, "{}".to_owned()),
            in_turn: Arc::default(),
            responder: None,
            account: DEFAULT_ACCOUNT.to_owned(),
            names_account: true,
            account_label: None,
            revocation: Revocation::Revoked,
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
}

/// The shared table.
pub(crate) type SharedStore = Arc<Mutex<FakeStore>>;

pub(crate) fn lock(store: &SharedStore) -> MutexGuard<'_, FakeStore> {
    store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A source of one kind over the shared table.
pub(crate) struct FakeSource {
    pub(crate) kind: SourceKind,
    pub(crate) store: SharedStore,
    /// The apps it serves and how.
    pub(crate) supported: HashMap<ConnectorId, Surfaces>,
    /// The overlay table, which decides what a native row is to.
    pub(crate) overlays: Overlays,
}

impl FakeSource {
    fn connection(&self, row: &FakeRow) -> SourceConnection<McpServer> {
        let api: Option<Arc<dyn ApiConnection>> = row.api.then(|| {
            Arc::new(FakeApi {
                key: row.key.clone(),
                response: row.response.clone(),
                in_turn: row.in_turn.clone(),
                responder: row.responder.clone(),
                account: row.names_account.then(|| row.account.clone()),
                downloads: row.names_account,
                store: self.store.clone(),
            }) as Arc<dyn ApiConnection>
        });

        SourceConnection {
            source: row.source,
            key: row.key.clone(),
            source_id: row.key.to_string(),
            name: row.name.clone(),
            account_label: row.account_label.clone(),
            enabled: row.enabled,
            grant: row.grant,
            mcp: Some(Arc::new(FakeMcp {
                name: row.name.clone(),
                tools: row.tools.clone(),
            })),
            api,
        }
    }

    fn is_mine(&self, row: &FakeRow, user: &MacroUserIdStr<'static>) -> bool {
        row.source == self.kind && row.user == *user
    }

    fn not_found(key: &ConnectorKey) -> rootcause::Report {
        rootcause::Report::new(SourceRefusal::NotFound(key.clone())).into_dynamic()
    }

    /// Change the user's row at `key` here.
    fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        change: impl FnOnce(&mut FakeRow),
    ) -> Result<(), rootcause::Report> {
        let mut store = lock(&self.store);
        let row = store
            .rows
            .iter_mut()
            .find(|row| self.is_mine(row, user) && row.key == *key)
            .ok_or_else(|| Self::not_found(key))?;
        change(row);

        Ok(())
    }
}

#[async_trait::async_trait]
impl Source<McpServer> for FakeSource {
    fn kind(&self) -> SourceKind {
        self.kind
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

    async fn supports(&self, app: &ConnectorId) -> Result<Option<Surfaces>, rootcause::Report> {
        Ok(self.supported.get(app).copied())
    }

    async fn holders(
        &self,
        app: &ConnectorId,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
        let key = ConnectorKey::App(app.clone());
        let store = lock(&self.store);

        Ok(store
            .rows
            .iter()
            .filter(|row| row.source == self.kind && row.enabled)
            .filter(|row| resolve::identify(&self.connection(row), &self.overlays).contains(&key))
            .map(|row| row.user.clone())
            .collect())
    }

    async fn start_connect(
        &self,
        _user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        _connecting: ConnectingFor,
        surface: Option<ConnectSurface>,
    ) -> Result<ConnectStep, rootcause::Report> {
        // The account link opens the app's link page, as the real source
        // does; every other source a consent page of its own.
        if self.kind == SourceKind::GithubLink {
            let page = url::Url::parse(FAKE_GITHUB_LINK_PAGE)
                .map_err(|error| rootcause::report!("{error}"))?;
            return Ok(ConnectStep::OpenUrl(page));
        }
        let mut url = url::Url::parse("https://connect.fake.test/")
            .map_err(|error| rootcause::report!("{error}"))?;
        url.query_pairs_mut()
            .append_pair("source", &format!("{:?}", self.kind))
            .append_pair("key", &key.to_string());
        if let Some(surface) = surface {
            url.query_pairs_mut()
                .append_pair("surface", &format!("{surface:?}").to_lowercase());
        }

        Ok(ConnectStep::OpenUrl(url))
    }

    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        _completion: Option<&ConnectCompletion>,
    ) -> Result<Completed<SourceConnection<McpServer>>, rootcause::Report> {
        let key = ConnectorKey::App(app.clone());
        let Some(surfaces) = self.supported.get(app) else {
            return Err(rootcause::Report::new(SourceRefusal::Unsupported(key)).into_dynamic());
        };

        // Connecting again replaces the user's row for the app here; one
        // already held was announced when it was recorded (as the connector
        // service's event does).
        let mut store = lock(&self.store);
        let held = store.rows.len();
        store
            .rows
            .retain(|row| !(self.is_mine(row, user) && row.key == key));
        let announce = store.rows.len() == held;
        let row = FakeRow::new(user.clone(), self.kind, key, surfaces.api());
        store.rows.push(row.clone());

        Ok(Completed {
            connection: self.connection(&row),
            announce,
        })
    }

    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> Result<(), rootcause::Report> {
        self.update(user, key, |row| row.enabled = enabled)
    }

    async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        name: &str,
    ) -> Result<(), rootcause::Report> {
        self.update(user, key, |row| row.name = name.to_owned())
    }

    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Revocation, rootcause::Report> {
        let mut store = lock(&self.store);
        let revocation = store
            .rows
            .iter()
            .find(|row| self.is_mine(row, user) && row.key == *key)
            .map(|row| row.revocation)
            .ok_or_else(|| Self::not_found(key))?;
        store
            .rows
            .retain(|row| !(self.is_mine(row, user) && row.key == *key));

        Ok(revocation)
    }

    /// Closing is removing: the fake holds no provider grant.
    async fn close(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), rootcause::Report> {
        self.remove(user, key).await.map(|_| ())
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
    ) -> Result<SourceConnection<McpServer>, rootcause::Report> {
        if added_by == AddedBy::Agent && !url.as_str().starts_with("https://") {
            return Err(
                rootcause::Report::new(SourceRefusal::NonPublic(url.clone())).into_dynamic(),
            );
        }

        let key = ConnectorKey::Server(url.clone());
        let mut store = lock(&self.store);
        if let Some(row) = store
            .rows
            .iter()
            .find(|row| self.is_mine(row, user) && row.key == key)
        {
            return Ok(self.connection(row));
        }

        let mut row = FakeRow::new(user.clone(), SourceKind::Native, key, false);
        row.name = name.to_owned();
        row.grant = GrantState::Missing;
        store.rows.push(row.clone());

        Ok(self.connection(&row))
    }
}

/// An MCP connection that dials an in-process server listing its tools.
struct FakeMcp {
    name: String,
    tools: Vec<String>,
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for FakeMcp {
    async fn dial(&self) -> Result<McpServer, rootcause::Report> {
        let (server_side, client_side) = tokio::io::duplex(SESSION_BUFFER);
        let server = FakeServer {
            name: self.name.clone(),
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

    /// Bearer `fake-token`, followed by `.agent-<id>`, `.session-<id>` and
    /// `.routine-<id>` for each part of `context` the caller named, so a test
    /// sees what reached the source.
    async fn upstream(
        &self,
        context: &connectors_core::tokens::CallContext,
    ) -> Result<Upstream, rootcause::Report> {
        let mut url = url::Url::parse("https://upstream.fake.test/mcp")
            .map_err(|error| rootcause::report!("{error}"))?;
        url.query_pairs_mut().append_pair("server", &self.name);
        let mut bearer = "fake-token".to_owned();
        for (part, id) in [
            ("agent", context.agent_id),
            ("session", context.agent_session_id),
            ("routine", context.routine_id),
        ] {
            if let Some(id) = id {
                bearer.push_str(&format!(".{part}-{id}"));
            }
        }

        Ok(Upstream::new(url, Some(bearer), http::HeaderMap::new()))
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
    fn credential_identity(&self) -> Option<&str> {
        self.account.as_deref()
    }

    fn downloads_bytes(&self) -> bool {
        self.downloads
    }

    async fn call(&self, request: ApiRequest) -> Result<ApiResponse, rootcause::Report> {
        let ApiBytesResponse {
            status,
            headers,
            body,
            ..
        } = self.answer(request);
        let body = String::from_utf8(body)
            .map_err(|_| rootcause::report!("a text call was answered with non-UTF-8 bytes"))?;
        Ok(ApiResponse {
            status,
            headers,
            body,
        })
    }

    async fn call_bytes(
        &self,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse, rootcause::Report> {
        if !self.downloads {
            return Err(rootcause::report!(
                "this connection cannot download file contents"
            ));
        }
        let mut answer = self.answer(request);
        if answer.body.len() as u64 > limit {
            answer.body.clear();
            answer.over_limit = true;
        }
        Ok(answer)
    }
}
