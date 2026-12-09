//! A fake of the three services for other crates' tests (feature
//! `test-fakes`).
//!
//! [`FakeConnectors`] builds the real [`Connectors`] over in-memory sources,
//! so a test can only be given states the services can produce: a test says
//! what a user holds, and the fake stores it in the source the rules count
//! for that user. Changes made through the services (connect, disable,
//! rename, remove) land in the same store and show in the next answer.

use crate::app_directory::NoAppDirectory;
use crate::composition::ConnectorCatalog;
use crate::mcp_runtime::RmcpRuntime;
use connectors_core::catalog::{ComposioApps, NangoApps, NangoPrecedence, Overlays};
use connectors_core::discovery::Catalog;
use connectors_core::models::{
    ApiBytesResponse, ApiResponse, ConnectorId, ConnectorKey, ServerUrl, Surfaces,
};
use connectors_core::ports::{
    GrantState, OverlayCatalog, RolloutFlagReader, RolloutFlags, Source, SourceKind,
};

use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use source::{FakeRow, FakeSource, FakeStore, SharedStore, lock};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

pub use source::{ApiCall, Responder};

/// The services as the facade builds them: over rmcp sessions.
type Connectors = connectors_core::service::Connectors<RmcpRuntime>;

/// The in-memory sources behind the fake.
pub mod source;

#[cfg(test)]
mod discovery_test;
#[cfg(test)]
mod service_test;
#[cfg(test)]
mod sign_in_test;
#[cfg(test)]
mod test;

/// A connection a test user holds.
#[derive(Clone, Debug)]
pub struct FakeConnection {
    key: FakeKey,
    name: Option<String>,
    enabled: bool,
    grant: GrantState,
    tools: Vec<String>,
    response: (http::StatusCode, String),
    in_turn: Vec<ApiBytesResponse>,
    responder: Option<Responder>,
    account: String,
    names_account: bool,
    downloads_bytes: bool,
    sessions: Option<Arc<AtomicUsize>>,
}

#[derive(Clone, Debug)]
enum FakeKey {
    App(String),
    Server(String),
}

impl FakeConnection {
    /// A connection to the catalog app `slug`, held in whichever source the
    /// rules count: the account link for GitHub, the native server for an
    /// overlaid app, and Pipedream (with API access) for any other; with
    /// `connect-v2` on, the connector or Nango, as the rules pick.
    pub fn app(slug: &str) -> Self {
        Self::new(FakeKey::App(slug.to_owned()))
    }

    /// A server added by URL.
    pub fn server(url: &str) -> Self {
        Self::new(FakeKey::Server(url.to_owned()))
    }

    fn new(key: FakeKey) -> Self {
        Self {
            key,
            name: None,
            enabled: true,
            grant: GrantState::Working,
            tools: Vec::new(),
            response: (http::StatusCode::OK, "{}".to_owned()),
            in_turn: Vec::new(),
            responder: None,
            account: source::DEFAULT_ACCOUNT.to_owned(),
            names_account: true,
            downloads_bytes: true,
            sessions: None,
        }
    }

    /// Its display name, which its tools are listed under.
    pub fn named(mut self, name: &str) -> Self {
        self.name = Some(name.to_owned());
        self
    }

    /// Turned off by the user.
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// Its grant no longer works.
    pub fn needs_reauth(mut self) -> Self {
        self.grant = GrantState::Dead;
        self
    }

    /// Its grant works but a call was refused for a scope it lacks:
    /// connecting again steps it up.
    pub fn needing_more_access(mut self) -> Self {
        self.grant = GrantState::NeedsScope;
        self
    }

    /// The tools its MCP server lists. Calling one answers `<name>:<tool>`.
    pub fn with_tools(mut self, tools: &[&str]) -> Self {
        self.tools = tools.iter().map(|tool| (*tool).to_owned()).collect();
        self
    }

    /// What every call to its API answers, where it has one.
    pub fn answering(mut self, status: http::StatusCode, body: &str) -> Self {
        self.response = (status, body.to_owned());
        self
    }

    /// Answer its API calls with `responses`, one per call in order, before
    /// falling back to what [`answering`](Self::answering) set: for a test of
    /// a vendor client's paging or retries. Text and byte answers share one
    /// queue; a text call is answered with a byte answer's body as UTF-8.
    pub fn answering_in_turn<Response: Into<ApiBytesResponse>>(
        mut self,
        responses: impl IntoIterator<Item = Response>,
    ) -> Self {
        self.in_turn = responses.into_iter().map(Into::into).collect();
        self
    }

    /// The vendor account its credential is for (default `fake`), which
    /// `ApiHandle::uses_same_credential` compares.
    pub fn with_account(mut self, account: &str) -> Self {
        self.account = account.to_owned();
        self
    }

    /// Its API credential names no vendor account (`credential_identity` is
    /// `None`), so a caller cannot tell whether the account changed.
    pub fn naming_no_account(mut self) -> Self {
        self.names_account = false;
        self
    }

    /// Its MCP upstream is a session its source caches, as Nango's agent
    /// sessions are: bearer `fake-session-1` until a call through it fails,
    /// then `fake-session-2`, and so on.
    pub fn cached_sessions(mut self) -> Self {
        self.sessions = Some(Arc::default());
        self
    }

    /// Its API cannot carry raw response bodies, so file contents cannot be
    /// downloaded through it.
    pub fn downloading_no_bytes(mut self) -> Self {
        self.downloads_bytes = false;
        self
    }

    /// Answer each API call from the call itself, after any
    /// [`answering_in_turn`](Self::answering_in_turn) responses: for a
    /// stateful model of a vendor API that reads the request's paging,
    /// filters or body.
    pub fn answering_with(
        mut self,
        responder: impl Fn(&ApiCall) -> ApiResponse + Send + Sync + 'static,
    ) -> Self {
        self.responder = Some(Responder(Arc::new(responder)));
        self
    }
}

/// Changes a user's stored app connection as they could through the
/// services: connecting another vendor account, or turning it off.
#[derive(Clone)]
pub struct FakeAccounts {
    store: SharedStore,
}

impl FakeAccounts {
    /// `user` connected `slug` again with another vendor `account`.
    pub fn switch(&self, user: &MacroUserIdStr<'static>, slug: &str, account: &str) {
        self.edit(user, slug, |row| row.account = account.to_owned());
    }

    /// `user` turned their `slug` connection off.
    pub fn disable(&self, user: &MacroUserIdStr<'static>, slug: &str) {
        self.edit(user, slug, |row| row.enabled = false);
    }

    fn edit(&self, user: &MacroUserIdStr<'static>, slug: &str, change: impl Fn(&mut FakeRow)) {
        let key = ConnectorKey::App(app(slug));
        for row in &mut lock(&self.store).rows {
            if &row.user == user && row.key == key {
                change(row);
            }
        }
    }
}

/// Builds [`Connectors`] over in-memory sources.
#[derive(Default)]
pub struct FakeConnectors {
    store: SharedStore,
    pipedream_apps: HashSet<ConnectorId>,
    connector_apps: HashMap<ConnectorId, Surfaces>,
    connector_servers: HashMap<ConnectorId, Vec<String>>,
    nango_apps: HashMap<ConnectorId, NangoPrecedence>,
    composio_apps: HashSet<ConnectorId>,
    overlays: Vec<(ConnectorId, ServerUrl)>,
    flags: HashMap<MacroUserIdStr<'static>, Result<RolloutFlags, String>>,
    held: Vec<(MacroUserIdStr<'static>, FakeConnection)>,
    unreachable: Vec<MacroUserIdStr<'static>>,
    pipedream_down: bool,
    connect_failures: HashMap<ConnectorId, FakeConnectFailure>,
}

/// How the connection service answers a fake connect it does not take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeConnectFailure {
    /// It is down.
    Unavailable,
    /// It is pacing Macro.
    RateLimited,
    /// It refuses Macro's request, as when the client is misconfigured.
    Refused,
    /// The user's consent was declined or went stale.
    Declined,
}

impl FakeConnectors {
    /// No apps, no connections, nobody flagged.
    pub fn new() -> Self {
        Self::default()
    }

    /// `slug` is in Pipedream's directory.
    pub fn with_catalog_app(mut self, slug: &str) -> Self {
        self.pipedream_apps.insert(app(slug));
        self
    }

    /// The connector service (ConnectV2) serves `slug`, with API access
    /// when `api`.
    pub fn with_connector_app(mut self, slug: &str, api: bool) -> Self {
        self.connector_apps
            .insert(app(slug), Surfaces::new(true, api));
        self
    }

    /// The connector service (ConnectV2) serves the provider `slug`, with
    /// API access when `api`, reaching the MCP servers `servers`: the
    /// products `<slug>_<server>` (Google's `drive` is `google_drive`) are
    /// reached through it.
    pub fn with_connector_provider(mut self, slug: &str, api: bool, servers: &[&str]) -> Self {
        self.connector_servers.insert(
            app(slug),
            servers.iter().map(|server| (*server).to_owned()).collect(),
        );
        self.with_connector_app(slug, api)
    }

    /// Nango serves `slug` to users on `connect-v2` and `nango`, over or
    /// under the connector.
    pub fn with_nango_app(mut self, slug: &str, precedence: NangoPrecedence) -> Self {
        self.nango_apps.insert(app(slug), precedence);
        self
    }

    /// Composio has an enabled auth config for `slug`: it serves it to users
    /// on `connect-v2` and `composio` where no source above it does.
    pub fn with_composio_app(mut self, slug: &str) -> Self {
        self.composio_apps.insert(app(slug));
        self
    }

    /// The `composio` rollout is on for `user`. Composio counts only beside
    /// `connect-v2` ([`Self::with_connect_v2_enabled`]).
    pub fn with_composio_enabled(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flag(user, |flags| flags.composio = true);
        self
    }

    /// The `connect-v2` rollout is on for `user`.
    pub fn with_connect_v2_enabled(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flag(user, |flags| flags.connect_v2 = true);
        self
    }

    /// The `nango` rollout is on for `user`. Nango counts only beside
    /// `connect-v2` ([`Self::with_connect_v2_enabled`]).
    pub fn with_nango_enabled(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flag(user, |flags| flags.nango = true);
        self
    }

    fn flag(&mut self, user: &MacroUserIdStr<'static>, set: impl FnOnce(&mut RolloutFlags)) {
        let mut flags = match self.flags.get(user) {
            Some(Ok(flags)) => *flags,
            _ => RolloutFlags::default(),
        };
        set(&mut flags);
        self.flags.insert(user.clone(), Ok(flags));
    }

    /// Reading the rollout flags for `user` fails.
    pub fn with_connect_v2_flag_failing(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags
            .insert(user.clone(), Err("the flag service is down".to_owned()));
        self
    }

    /// `slug` is overlaid: served by the vendor's own MCP server at `url`.
    pub fn with_overlay(mut self, slug: &str, url: &str) -> Self {
        self.overlays.push((app(slug), server_url(url)));
        self
    }

    /// No source can list `user`'s connections, as when a store is down.
    /// Every user it holds still counts as a candidate holder of their apps.
    pub fn with_connections_unreachable(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.unreachable.push(user.clone());
        self
    }

    /// Pipedream is down: connecting, asking what it serves and addressing
    /// an app there fail as an outage, as when its API answers 503. The
    /// connections it holds still list, from Macro's own table, and the
    /// fake connections' own calls still answer.
    pub fn with_pipedream_down(mut self) -> Self {
        self.pipedream_down = true;
        self
    }

    /// Connecting `slug` fails as the connector source reports `failure`.
    pub fn with_connect_failing(mut self, slug: &str, failure: FakeConnectFailure) -> Self {
        self.connect_failures.insert(app(slug), failure);
        self
    }

    /// `user` holds `connection`.
    pub fn with_connection(
        mut self,
        user: &MacroUserIdStr<'static>,
        connection: FakeConnection,
    ) -> Self {
        self.held.push((user.clone(), connection));
        self
    }

    /// The services over everything set up so far. Building again resets
    /// the store to the set-up state.
    ///
    /// # Panics
    ///
    /// On a slug or URL that does not parse: a test set-up mistake.
    pub fn build(&self) -> Connectors {
        let overlays = Overlays::new(self.overlays.clone());
        let mut pipedream_apps = self.pipedream_apps.clone();
        let rows = self
            .held
            .iter()
            .map(|(user, connection)| self.row(user, connection, &mut pipedream_apps))
            .collect();
        *lock(&self.store) = FakeStore {
            rows,
            api_calls: Vec::new(),
            unreachable: self.unreachable.clone(),
            down: if self.pipedream_down {
                vec![SourceKind::Pipedream]
            } else {
                Vec::new()
            },
            connect_failures: self.connect_failures.clone(),
        };

        let source = |kind: SourceKind, supported: HashMap<ConnectorId, Surfaces>| FakeSource {
            kind,
            store: self.store.clone(),
            supported,
            overlays: overlays.clone(),
            servers: match kind {
                SourceKind::ConnectV2 => self.connector_servers.clone(),
                _ => HashMap::new(),
            },
        };
        let pipedream_supported = pipedream_apps
            .into_iter()
            .map(|app| {
                (
                    app,
                    Surfaces::new(true, true)
                        .naming_account(true)
                        .downloading(true),
                )
            })
            .collect();
        let github_supported = HashMap::from([(ConnectorId::github(), Surfaces::new(true, false))]);
        let nango_supported = self
            .nango_apps
            .keys()
            .map(|app| {
                (
                    app.clone(),
                    Surfaces::new(true, true)
                        .naming_account(true)
                        .downloading(true),
                )
            })
            .collect();
        let composio_supported = self
            .composio_apps
            .iter()
            .map(|app| (app.clone(), Surfaces::new(true, true).naming_account(true)))
            .collect();
        let sources: Vec<Arc<dyn Source<McpServer>>> = vec![
            Arc::new(source(SourceKind::Native, HashMap::new())),
            Arc::new(source(SourceKind::GithubLink, github_supported)),
            Arc::new(source(SourceKind::Pipedream, pipedream_supported)),
            Arc::new(source(SourceKind::ConnectV2, self.connector_apps.clone())),
            Arc::new(source(SourceKind::Nango, nango_supported)),
            Arc::new(source(SourceKind::Composio, composio_supported)),
        ];
        let servers = Arc::new(source(SourceKind::Native, HashMap::new()));

        Connectors::new(
            sources,
            Some(servers),
            FakeRolloutFlags(self.flags.clone()),
            FakeOverlays(overlays),
            NangoApps::new(self.nango_apps.clone()),
            ComposioApps::new(self.composio_apps.clone()),
        )
    }

    /// The services and an empty catalog for testing routes without a hosted directory.
    pub fn build_with_empty_catalog(&self) -> (Connectors, ConnectorCatalog) {
        let connectors = self.build();
        let catalog = Catalog::new(Arc::new(NoAppDirectory), connectors.clone());
        (connectors, catalog)
    }

    /// A handle on the store that outlives this builder, for a test to
    /// change a user's connection while a client is reading through it.
    pub fn accounts(&self) -> FakeAccounts {
        FakeAccounts {
            store: self.store.clone(),
        }
    }

    /// Every API call made through connectors built here, in order.
    pub fn api_calls(&self) -> Vec<ApiCall> {
        lock(&self.store).api_calls.clone()
    }

    /// The row `connection` is stored as for `user`, in the source that
    /// counts for it.
    fn row(
        &self,
        user: &MacroUserIdStr<'static>,
        connection: &FakeConnection,
        pipedream_apps: &mut HashSet<ConnectorId>,
    ) -> FakeRow {
        let (flagged, nango_flagged, composio_flagged) = match self.flags.get(user) {
            Some(Ok(flags)) => (
                flags.connect_v2,
                flags.connect_v2 && flags.nango,
                flags.connect_v2 && flags.composio,
            ),
            _ => (false, false, false),
        };
        let (source, key, api) = match &connection.key {
            FakeKey::Server(url) => (
                SourceKind::Native,
                ConnectorKey::Server(server_url(url)),
                false,
            ),
            FakeKey::App(slug) => {
                let app = app(slug);
                let overlay = self.overlays.iter().find(|(overlaid, _)| *overlaid == app);
                let served = flagged.then(|| self.connector_apps.get(&app)).flatten();
                let nango = nango_flagged.then(|| self.nango_apps.get(&app)).flatten();
                let composio = composio_flagged && self.composio_apps.contains(&app);
                match overlay {
                    _ if app == ConnectorId::github() => {
                        (SourceKind::GithubLink, ConnectorKey::App(app), false)
                    }
                    _ if nango == Some(&NangoPrecedence::OverConnector) => {
                        (SourceKind::Nango, ConnectorKey::App(app), true)
                    }
                    _ if served.is_some() => (
                        SourceKind::ConnectV2,
                        ConnectorKey::App(app),
                        served.is_some_and(|surfaces| surfaces.api()),
                    ),
                    _ if nango.is_some() => (SourceKind::Nango, ConnectorKey::App(app), true),
                    _ if composio => (SourceKind::Composio, ConnectorKey::App(app), true),
                    Some((_, url)) => {
                        (SourceKind::Native, ConnectorKey::Server(url.clone()), false)
                    }
                    None => {
                        pipedream_apps.insert(app.clone());
                        (SourceKind::Pipedream, ConnectorKey::App(app), true)
                    }
                }
            }
        };

        let mut row = FakeRow::new(user.clone(), source, key, api);
        if let Some(name) = &connection.name {
            row.name = name.clone();
        }
        row.enabled = connection.enabled;
        row.grant = connection.grant;
        row.tools = connection.tools.clone();
        row.response = connection.response.clone();
        row.in_turn = Arc::new(std::sync::Mutex::new(
            connection.in_turn.iter().cloned().collect(),
        ));
        row.responder = connection.responder.clone();
        row.account = connection.account.clone();
        row.names_account = connection.names_account;
        row.downloads_bytes = connection.downloads_bytes;
        row.sessions = connection.sessions.clone();

        row
    }
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap_or_else(|error| panic!("fake set-up: {error}"))
}

fn server_url(url: &str) -> ServerUrl {
    ServerUrl::parse(url).unwrap_or_else(|error| panic!("fake set-up: {error}"))
}

/// The rollout flags as set up; unset users are off.
pub(crate) struct FakeRolloutFlags(
    pub(crate) HashMap<MacroUserIdStr<'static>, Result<RolloutFlags, String>>,
);

impl RolloutFlagReader for FakeRolloutFlags {
    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<RolloutFlags, rootcause::Report> {
        match self.0.get(user) {
            Some(Ok(flags)) => Ok(*flags),
            Some(Err(message)) => Err(rootcause::report!("{message}")),
            None => Ok(RolloutFlags::default()),
        }
    }
}

/// The overlay table as set up.
/// The overlay table as a fixed value, for tests that build services by hand.
pub struct FakeOverlays(pub Overlays);

impl OverlayCatalog for FakeOverlays {
    async fn overlays(&self) -> Result<Overlays, rootcause::Report> {
        Ok(self.0.clone())
    }
}
