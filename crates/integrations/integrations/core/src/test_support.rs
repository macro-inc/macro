//! What the rule and service tests share: neutral source ids, connections
//! nobody dials, and a source that answers from memory. No vendor is named
//! here; sources are `alpha`, `beta`, `gamma` and `servers`.

use crate::models::{
    AddedBy, ApiBytesResponse, ApiRequest, ApiResponse, ConnectStep, ConnectingFor, ConnectorId,
    ConnectorKey, ServerUrl, Upstream, VendorRevocation,
};
use crate::ports::{DialedServer, GrantState, McpRuntime, SourceRefusal};
use crate::served::{AuditSink, ConnectionRef, ServedBy, ServedCall, ServedResult};
use crate::serving::{EndpointName, SourceApp, SourceAppId};
use crate::source::{
    ApiConnection, ApiConnectionTraits, ApiTraits, ConnectRequest, ConnectTarget, ConnectionChange,
    Dialed, Finish, Finished, Holders, McpConnection, Provider, Removal, RemoveMode,
    ServerDirectory, Source, SourceConnection, SourceId, SourceInfo, UserId,
};
use std::sync::{Arc, Mutex};

/// Resolving never dials, so the tests need no real session type.
pub(crate) struct NoSession;

pub(crate) const ALPHA: SourceId = SourceId::new("alpha");
pub(crate) const BETA: SourceId = SourceId::new("beta");
pub(crate) const GAMMA: SourceId = SourceId::new("gamma");
pub(crate) const SERVERS: SourceId = SourceId::new("servers");

pub(crate) fn user() -> UserId {
    UserId::parse_from_str("macro|user@example.com").unwrap()
}

pub(crate) fn other_user() -> UserId {
    UserId::parse_from_str("macro|other@example.com").unwrap()
}

pub(crate) fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

pub(crate) fn app_key(slug: &str) -> ConnectorKey {
    ConnectorKey::App(app(slug))
}

pub(crate) fn source_app(id: &str) -> SourceAppId {
    SourceAppId::parse(id).unwrap()
}

pub(crate) fn server(url: &str) -> ServerUrl {
    ServerUrl::parse(url).unwrap()
}

pub(crate) fn server_key(url: &str) -> ConnectorKey {
    ConnectorKey::Server(server(url))
}

/// A connection the rules may pick but no test dials or calls.
pub(crate) struct Undialed {
    pub(crate) identity: Option<String>,
}

#[async_trait::async_trait]
impl McpConnection<NoSession> for Undialed {
    async fn dial(&self) -> Result<Vec<Dialed<NoSession>>, rootcause::Report> {
        Err(rootcause::report!("not dialed in tests"))
    }

    async fn upstream(&self) -> Result<Upstream, rootcause::Report> {
        Err(rootcause::report!("not addressed in tests"))
    }
}

#[async_trait::async_trait]
impl ApiConnection for Undialed {
    fn traits(&self) -> ApiConnectionTraits<'_> {
        ApiConnectionTraits {
            identity: self.identity.as_deref(),
            downloads: false,
        }
    }

    async fn call(&self, _request: ApiRequest) -> ServedResult<ApiResponse> {
        Err(undialed().serve(rootcause::report!("not called in tests")))
    }

    async fn call_bytes(
        &self,
        _request: ApiRequest,
        _limit: u64,
    ) -> ServedResult<ApiBytesResponse> {
        Err(undialed().serve(rootcause::report!("not called in tests")))
    }
}

fn undialed() -> ServedBy {
    ServedBy::new(
        ALPHA,
        source_app("undialed"),
        ConnectionRef::new("undialed"),
    )
}

/// An enabled, working connection to the source apps `apps`, kept under
/// `key`, with MCP and an API. Its name and id are `name`.
pub(crate) fn connection(
    name: &str,
    key: ConnectorKey,
    apps: &[&str],
) -> SourceConnection<NoSession> {
    SourceConnection {
        integration: None,
        id: ConnectionRef::new(name),
        key,
        apps: apps.iter().map(|id| source_app(id)).collect(),
        name: name.to_owned(),
        icon: None,
        enabled: true,
        grant: GrantState::Working,
        auth: None,
        mcp: Some(Arc::new(Undialed { identity: None })),
        api: Some(Arc::new(Undialed {
            identity: Some(format!("{name}-credential")),
        })),
    }
}

/// A connection held at `apps[0]`'s own app key: what most sources report.
pub(crate) fn app_connection(name: &str, apps: &[&str]) -> SourceConnection<NoSession> {
    connection(name, app_key(apps[0]), apps)
}

/// A server added by URL: no source apps, no API, no grant yet.
pub(crate) fn server_connection(name: &str, url: &str) -> SourceConnection<NoSession> {
    SourceConnection {
        integration: None,
        grant: GrantState::Missing,
        api: None,
        icon: Some(crate::serving::fixture::icon(name)),
        ..connection(name, server_key(url), &[])
    }
}

/// A source answering from memory, recording what it was asked to do.
pub(crate) struct FakeSource {
    pub(crate) info: SourceInfo,
    pub(crate) apps: Mutex<Result<Vec<SourceApp>, String>>,
    pub(crate) held: Mutex<Vec<(UserId, SourceConnection<NoSession>)>>,
    /// Refuse managed accounts, as an account link does.
    pub(crate) signed_in_only: bool,
    /// The flows it started: state → user and the handle finishing records.
    pub(crate) flows: Mutex<Vec<(String, UserId, ConnectorKey)>>,
    /// Every operation, in order, as text.
    pub(crate) calls: Mutex<Vec<String>>,
    /// Users `Holders` answers.
    pub(crate) holders: Mutex<Vec<UserId>>,
    /// A listing failure, when set.
    pub(crate) down: Mutex<bool>,
}

impl FakeSource {
    pub(crate) fn new(id: SourceId) -> Arc<Self> {
        Arc::new(Self {
            info: SourceInfo {
                id,
                provider: Provider {
                    key: id.as_str(),
                    name: id.as_str(),
                    third_party: id != ALPHA,
                },
                api: ApiTraits::default(),
            },
            apps: Mutex::new(Ok(Vec::new())),
            held: Mutex::new(Vec::new()),
            signed_in_only: false,
            flows: Mutex::new(Vec::new()),
            calls: Mutex::new(Vec::new()),
            holders: Mutex::new(Vec::new()),
            down: Mutex::new(false),
        })
    }

    pub(crate) fn signed_in_only(id: SourceId) -> Arc<Self> {
        let mut source = Arc::try_unwrap(Self::new(id)).ok().unwrap();
        source.signed_in_only = true;
        Arc::new(source)
    }

    /// Lists `ids` in its catalog, each with MCP and API endpoints and a
    /// display name and icon derived from the id.
    pub(crate) fn listing(self: &Arc<Self>, ids: &[&str]) -> Arc<Self> {
        *self.apps.lock().unwrap() = Ok(ids
            .iter()
            .map(|id| {
                SourceApp::new(
                    source_app(id),
                    [EndpointName::mcp(), EndpointName::api()],
                    crate::serving::fixture::icon(id),
                )
                .named(Some(format!("{id} app")))
            })
            .collect());
        Arc::clone(self)
    }

    pub(crate) fn holding(self: &Arc<Self>, user: UserId, connection: SourceConnection<NoSession>) {
        self.held.lock().unwrap().push((user, connection));
    }

    pub(crate) fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }
}

#[async_trait::async_trait]
impl Source<NoSession> for FakeSource {
    fn info(&self) -> SourceInfo {
        self.info
    }

    async fn apps(&self) -> Result<Vec<SourceApp>, rootcause::Report> {
        self.apps
            .lock()
            .unwrap()
            .clone()
            .map_err(|error| rootcause::report!("{error}"))
    }

    async fn connections(
        &self,
        user: &UserId,
    ) -> Result<Vec<SourceConnection<NoSession>>, rootcause::Report> {
        if *self.down.lock().unwrap() {
            return Err(rootcause::report!("store down"));
        }
        Ok(self
            .held
            .lock()
            .unwrap()
            .iter()
            .filter(|(holder, _)| holder == user)
            .map(|(_, connection)| connection.clone())
            .collect())
    }

    async fn connect(&self, request: ConnectRequest<'_>) -> Result<ConnectStep, rootcause::Report> {
        if self.signed_in_only && request.connecting == ConnectingFor::ManagedAccount {
            return Err(rootcause::Report::new(SourceRefusal::SignedInAccountOnly).into_dynamic());
        }
        let target = match request.target {
            ConnectTarget::App(app) => format!("app:{app}"),
            ConnectTarget::Server(url) => format!("server:{url}"),
        };
        self.record(format!("connect {target}"));
        Ok(ConnectStep::OpenUrl(
            url::Url::parse("https://connect.example.com/start").unwrap(),
        ))
    }

    async fn finish(&self, finish: Finish<'_>) -> Result<Option<Finished>, rootcause::Report> {
        match finish {
            Finish::Redirect {
                redirect,
                may_finish,
            } => {
                let flows = self.flows.lock().unwrap();
                let Some((_, owner, key)) =
                    flows.iter().find(|(state, _, _)| *state == redirect.state)
                else {
                    return Ok(None);
                };
                if may_finish.is_some_and(|accounts| !accounts.contains(owner)) {
                    return Ok(None);
                }
                self.record(format!("finish redirect {}", redirect.state));
                Ok(Some(Finished {
                    user: owner.clone(),
                    key: key.clone(),
                }))
            }
            Finish::Returned { user, app } => {
                self.record(format!("finish returned {app}"));
                let held = self.held.lock().unwrap();
                Ok(held
                    .iter()
                    .find(|(holder, connection)| holder == user && connection.apps.contains(app))
                    .map(|(holder, connection)| Finished {
                        user: holder.clone(),
                        key: connection.key.clone(),
                    }))
            }
        }
    }

    async fn update(
        &self,
        _user: &UserId,
        key: &ConnectorKey,
        change: &ConnectionChange,
    ) -> Result<(), rootcause::Report> {
        self.record(format!("update {key} {change:?}"));
        Ok(())
    }

    async fn remove(
        &self,
        user: &UserId,
        key: &ConnectorKey,
        mode: RemoveMode,
    ) -> Result<Removal, rootcause::Report> {
        self.record(format!("remove {key} {mode:?}"));
        self.held
            .lock()
            .unwrap()
            .retain(|(holder, connection)| !(holder == user && connection.key == *key));
        Ok(Removal {
            revocation: Some(VendorRevocation::Revoked),
        })
    }
}

#[async_trait::async_trait]
impl Holders for FakeSource {
    async fn holders(&self, apps: &[SourceAppId]) -> Result<Vec<UserId>, rootcause::Report> {
        let mut apps: Vec<String> = apps.iter().map(ToString::to_string).collect();
        apps.sort();
        self.record(format!("holders {}", apps.join(",")));
        Ok(self.holders.lock().unwrap().clone())
    }
}

#[async_trait::async_trait]
impl ServerDirectory<NoSession> for FakeSource {
    async fn add_server(
        &self,
        user: &UserId,
        url: &ServerUrl,
        name: &str,
        _added_by: AddedBy,
        static_auth: Option<crate::models::StaticServerAuth>,
    ) -> Result<SourceConnection<NoSession>, rootcause::Report> {
        let mut added = server_connection(name, url.as_str());
        if let Some(auth) = static_auth {
            added.grant = GrantState::Working;
            added.auth = Some(auth.metadata());
        } else {
            added.auth = Some(crate::models::ServerAuth::OAuth);
        }
        self.held
            .lock()
            .unwrap()
            .push((user.clone(), added.clone()));
        Ok(added)
    }
}

/// The MCP runtime of the tests: its tools are the number of sessions.
pub(crate) struct CountingRuntime;

impl McpRuntime for CountingRuntime {
    type Server = NoSession;
    type Tools = usize;

    async fn assemble(servers: Vec<DialedServer<NoSession>>, _audit: Arc<dyn AuditSink>) -> usize {
        servers.len()
    }
}

/// An audit sink that keeps nothing.
pub(crate) struct NoAudit;

impl AuditSink for NoAudit {
    fn record(&self, _call: ServedCall) {}
}
