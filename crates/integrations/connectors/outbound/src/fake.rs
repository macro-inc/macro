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
use connectors_core::catalog::Overlays;
use connectors_core::discovery::Catalog;
use connectors_core::models::{
    ApiBytesResponse, ApiResponse, ConnectorId, ConnectorKey, Revocation, ServerUrl, Surfaces,
};
use connectors_core::ports::{
    ConnectorServiceFlagReader, GrantState, OverlayCatalog, Source, SourceKind,
};

use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use source::{FakeRow, FakeSource, FakeStore, SharedStore, lock};
use std::collections::HashMap;
use std::sync::Arc;

pub use service_backed::over_connector_service;
pub use source::{ApiCall, Responder};

/// The services as the facade builds them: over rmcp sessions.
type Connectors = connectors_core::service::Connectors<RmcpRuntime>;

/// The in-memory sources behind the fake.
pub mod source;

mod service_backed;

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
    account_label: Option<String>,
    revocation: Revocation,
}

#[derive(Clone, Debug)]
enum FakeKey {
    App(String),
    Server(String),
}

impl FakeConnection {
    /// A connection to the catalog app `slug`, held in whichever source the
    /// rules count for its user: the connector service where it lists the
    /// app, the account link for GitHub, the native server for an overlaid
    /// app. Any other app is added to the service's catalog with API access
    /// and held there, so it counts while the user's rollout is on.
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
            account_label: None,
            revocation: Revocation::Revoked,
        }
    }

    /// What removing it does to its grant at the app (default revoked).
    pub fn revoking(mut self, revocation: Revocation) -> Self {
        self.revocation = revocation;
        self
    }

    /// The vendor account it is signed in to, as its source labels it
    /// (an email or workspace); none by default.
    pub fn labelled(mut self, label: &str) -> Self {
        self.account_label = Some(label.to_owned());
        self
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

    /// Its API names no vendor account and cannot download file contents:
    /// for a test of a caller that must refuse such a connection.
    pub fn naming_no_account(mut self) -> Self {
        self.names_account = false;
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
    service_apps: HashMap<ConnectorId, Surfaces>,
    overlays: Vec<(ConnectorId, ServerUrl)>,
    flags: HashMap<MacroUserIdStr<'static>, Result<bool, String>>,
    held: Vec<(MacroUserIdStr<'static>, FakeConnection)>,
    unreachable: Vec<MacroUserIdStr<'static>>,
}

impl FakeConnectors {
    /// No apps, no connections, the connector service's rollout on for
    /// everyone.
    pub fn new() -> Self {
        Self::default()
    }

    /// The connector service lists `slug`, with MCP and API access.
    pub fn with_catalog_app(self, slug: &str) -> Self {
        self.with_service_app(slug, true)
    }

    /// The connector service lists `slug`, with API access when `api`.
    pub fn with_service_app(mut self, slug: &str, api: bool) -> Self {
        self.service_apps
            .insert(app(slug), Surfaces::new(true, api));
        self
    }

    /// `slug` is overlaid: served by the vendor's own MCP server at `url`.
    pub fn with_overlay(mut self, slug: &str, url: &str) -> Self {
        self.overlays.push((app(slug), server_url(url)));
        self
    }

    /// The connector service's rollout is on for `user`, as it is for
    /// everyone unless set otherwise.
    pub fn with_connector_service_on(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags.insert(user.clone(), Ok(true));
        self
    }

    /// The connector service's rollout is off for `user`: only native
    /// servers and the GitHub link count for them.
    pub fn with_connector_service_off(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags.insert(user.clone(), Ok(false));
        self
    }

    /// Reading the rollout flag for `user` fails.
    pub fn with_connector_service_flag_failing(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags
            .insert(user.clone(), Err("the flag service is down".to_owned()));
        self
    }

    /// No source can list `user`'s connections, as when a store is down.
    /// Every user it holds still counts as a candidate holder of their apps.
    pub fn with_connections_unreachable(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.unreachable.push(user.clone());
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
        let mut service_apps = self.service_apps.clone();
        let rows = self
            .held
            .iter()
            .map(|(user, connection)| self.row(user, connection, &mut service_apps))
            .collect();
        *lock(&self.store) = FakeStore {
            rows,
            api_calls: Vec::new(),
            unreachable: self.unreachable.clone(),
        };

        let source = |kind: SourceKind, supported: HashMap<ConnectorId, Surfaces>| FakeSource {
            kind,
            store: self.store.clone(),
            supported,
            overlays: overlays.clone(),
        };
        let github_supported = HashMap::from([(ConnectorId::github(), Surfaces::new(true, false))]);
        let sources: Vec<Arc<dyn Source<McpServer>>> = vec![
            Arc::new(source(SourceKind::Native, HashMap::new())),
            Arc::new(source(SourceKind::GithubLink, github_supported)),
            Arc::new(source(SourceKind::ConnectorService, service_apps)),
        ];
        let servers = Arc::new(source(SourceKind::Native, HashMap::new()));

        Connectors::new(
            sources,
            Some(servers),
            FakeConnectorServiceFlag(self.flags.clone()),
            FakeOverlays(overlays),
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
    /// counts for them.
    fn row(
        &self,
        user: &MacroUserIdStr<'static>,
        connection: &FakeConnection,
        service_apps: &mut HashMap<ConnectorId, Surfaces>,
    ) -> FakeRow {
        let flagged = matches!(self.flags.get(user), None | Some(Ok(true)));
        let (source, key, api) = match &connection.key {
            FakeKey::Server(url) => (
                SourceKind::Native,
                ConnectorKey::Server(server_url(url)),
                false,
            ),
            FakeKey::App(slug) => {
                let app = app(slug);
                let overlay = self.overlays.iter().find(|(overlaid, _)| *overlaid == app);
                match (
                    flagged.then(|| self.service_apps.get(&app)).flatten(),
                    overlay,
                ) {
                    (Some(surfaces), _) => (
                        SourceKind::ConnectorService,
                        ConnectorKey::App(app),
                        surfaces.api(),
                    ),
                    (None, _) if app == ConnectorId::github() => {
                        (SourceKind::GithubLink, ConnectorKey::App(app), false)
                    }
                    (None, Some((_, url))) => {
                        (SourceKind::Native, ConnectorKey::Server(url.clone()), false)
                    }
                    (None, None) => {
                        let api = service_apps
                            .entry(app.clone())
                            .or_insert(Surfaces::new(true, true))
                            .api();
                        (SourceKind::ConnectorService, ConnectorKey::App(app), api)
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
        row.account_label = connection.account_label.clone();
        row.revocation = connection.revocation;

        row
    }
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap_or_else(|error| panic!("fake set-up: {error}"))
}

fn server_url(url: &str) -> ServerUrl {
    ServerUrl::parse(url).unwrap_or_else(|error| panic!("fake set-up: {error}"))
}

/// The flag as set up; unset users are on.
pub(crate) struct FakeConnectorServiceFlag(
    pub(crate) HashMap<MacroUserIdStr<'static>, Result<bool, String>>,
);

impl ConnectorServiceFlagReader for FakeConnectorServiceFlag {
    async fn read(&self, user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        match self.0.get(user) {
            Some(Ok(on)) => Ok(*on),
            Some(Err(message)) => Err(rootcause::report!("{message}")),
            None => Ok(true),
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
