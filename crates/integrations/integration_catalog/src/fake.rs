//! A fake of the three services for other crates' tests (feature
//! `test-fakes`).
//!
//! [`FakeConnectors`] builds the real [`Connectors`] over in-memory sources,
//! so a test can only be given states the services can produce: a test says
//! what a user holds, and the fake stores it in the source the rules count
//! for that user. Changes made through the services (connect, disable,
//! rename, remove) land in the same store and show in the next answer.

use crate::composition::ConnectorCatalog;
use integrations_core::mcp_runtime::RmcpRuntime;
use integrations_core::models::{
    ApiBytesResponse, ApiResponse, ConnectorId, ConnectorKey, ServerUrl,
};
use integrations_core::ports::GrantState;
use integrations_core::serving::{
    CatalogTable, IntegrationRow, ServingStatus, SourceAppId, SourceState,
};
use integrations_core::source::{ApiTraits, Registered, SourceId, SourceSet};

use macro_user_id::user_id::MacroUserIdStr;
use source::{FakeApp, FakeRow, FakeSource, FakeStore, SharedStore, info, lock};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

pub use source::{ApiCall, FAKE_GITHUB_LINK_PAGE, Responder};

/// The sources the fake builds, by the real sources' ids: Macro's own
/// (the GitHub link and the built-in vendor servers), servers users add by
/// URL, and the hosted source that serves every other app (Macro Connect's
/// id).
pub const NATIVE: SourceId = source_native::ID;
/// See [`NATIVE`].
pub const CUSTOM: SourceId = source_custom::ID;
/// See [`NATIVE`].
pub const HOSTED: SourceId = source_macro_connect::ID;

/// The services as the facade builds them: over rmcp sessions.
type Connectors = integrations_core::service::Connectors<RmcpRuntime>;

/// The in-memory sources behind the fake.
pub mod source;

#[cfg(test)]
mod audit_test;
#[cfg(test)]
mod service_test;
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
    /// A connection to the catalog app `slug`, held in the source serving
    /// it: the account link for GitHub, the vendor server for an overlaid
    /// app, and the hosted source (with API access) for any other.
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
        let slug = app(slug);
        let source_app = SourceAppId::from(&slug);
        let key = ConnectorKey::App(slug);
        for row in &mut lock(&self.store).rows {
            if &row.user == user && (row.key == key || row.apps.contains(&source_app)) {
                change(row);
            }
        }
    }
}

/// Builds [`Connectors`] over in-memory sources.
#[derive(Default)]
pub struct FakeConnectors {
    store: SharedStore,
    /// Apps the hosted source serves, with API access.
    catalog_apps: BTreeSet<ConnectorId>,
    /// Providers the hosted source serves: API access, and their MCP
    /// servers (each a product `<provider>_<server>`).
    providers: BTreeMap<ConnectorId, (bool, Vec<String>)>,
    overlays: Vec<(ConnectorId, ServerUrl)>,
    held: Vec<(MacroUserIdStr<'static>, FakeConnection)>,
    unreachable: Vec<MacroUserIdStr<'static>>,
    down: Vec<SourceId>,
    connect_failures: std::collections::HashMap<ConnectorId, FakeConnectFailure>,
    row_changes: Vec<RowChange>,
    source_states: Vec<SourceState>,
    audit: integrations_outbound::audit::RecordingAuditSink,
}

/// A change to the seeded catalog rows.
type RowChange = Arc<dyn Fn(&mut IntegrationRow) + Send + Sync>;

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

/// Where a fake connection is stored.
struct Placement {
    source: SourceId,
    key: ConnectorKey,
    apps: Vec<SourceAppId>,
    api: bool,
    servers: Vec<String>,
}

impl FakeConnectors {
    /// No apps, no connections.
    pub fn new() -> Self {
        Self::default()
    }

    /// The hosted source serves `slug`, with MCP and API access.
    pub fn with_catalog_app(mut self, slug: &str) -> Self {
        self.catalog_apps.insert(app(slug));
        self
    }

    /// The hosted source serves the provider `slug`, with API access when
    /// `api`, reaching the MCP servers `servers`: the products
    /// `<slug>_<server>` (Google's `drive` is `google_drive`) are part of it
    /// and reached through its connection.
    pub fn with_connector_provider(mut self, slug: &str, api: bool, servers: &[&str]) -> Self {
        self.providers.insert(
            app(slug),
            (
                api,
                servers.iter().map(|server| (*server).to_owned()).collect(),
            ),
        );
        self
    }

    /// `slug` is a built-in vendor server at `url`, served by Macro's own
    /// source unless the hosted source serves it too.
    pub fn with_overlay(mut self, slug: &str, url: &str) -> Self {
        self.overlays.push((app(slug), server_url(url)));
        self
    }

    /// No source can list `user`'s connections, as when a store is down.
    pub fn with_connections_unreachable(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.unreachable.push(user.clone());
        self
    }

    /// `source`'s vendor is down: connecting through it fails as an
    /// outage. Its connections still list and their calls still answer.
    pub fn with_source_down(mut self, source: SourceId) -> Self {
        self.down.push(source);
        self
    }

    /// Connecting `slug` fails as the connector source reports `failure`.
    pub fn with_connect_failing(mut self, slug: &str, failure: FakeConnectFailure) -> Self {
        self.connect_failures.insert(app(slug), failure);
        self
    }

    /// The catalog rows of `slug` on every source that has one are in
    /// `status`, telling users `copy`.
    pub fn with_row_status(
        mut self,
        slug: &str,
        status: ServingStatus,
        copy: Option<&str>,
    ) -> Self {
        let app = app(slug);
        let copy = copy.map(str::to_owned);
        self.row_changes
            .push(Arc::new(move |row: &mut IntegrationRow| {
                if row.integration == app {
                    row.status = status;
                    row.user_copy.clone_from(&copy);
                }
            }));
        self
    }

    /// `source` is in `status`, telling users `copy`.
    pub fn with_source_status(
        mut self,
        source: SourceId,
        status: ServingStatus,
        copy: Option<&str>,
    ) -> Self {
        let mut state = SourceState::healthy(source);
        state.status = status;
        state.user_copy = copy.map(str::to_owned);
        self.source_states.retain(|held| held.source != source);
        self.source_states.push(state);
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
        // An app a test user holds that nothing serves is the hosted
        // source's.
        let mut catalog_apps = self.catalog_apps.clone();
        for (_, connection) in &self.held {
            if let FakeKey::App(slug) = &connection.key {
                let slug = app(slug);
                if slug != github() && !self.overlaid(&slug) && !self.providers.contains_key(&slug)
                {
                    catalog_apps.insert(slug);
                }
            }
        }
        let rows = self
            .held
            .iter()
            .map(|(user, connection)| self.row(user, connection, &catalog_apps))
            .collect();
        *lock(&self.store) = FakeStore {
            rows,
            api_calls: Vec::new(),
            unreachable: self.unreachable.clone(),
            down: self.down.clone(),
            connect_failures: self.connect_failures.clone(),
            holder_asks: Vec::new(),
        };

        let mut native_apps: BTreeMap<SourceAppId, FakeApp> = self
            .overlays
            .iter()
            .map(|(slug, url)| {
                (
                    SourceAppId::from(slug),
                    FakeApp {
                        api: false,
                        link: false,
                        server: Some(url.clone()),
                    },
                )
            })
            .collect();
        native_apps.insert(
            SourceAppId::from(&github()),
            FakeApp {
                api: false,
                link: true,
                server: None,
            },
        );
        let native = Arc::new(FakeSource {
            info: info(NATIVE, "Macro", false, ApiTraits::default()),
            store: self.store.clone(),
            apps: native_apps,
        });
        let custom = Arc::new(FakeSource {
            info: info(CUSTOM, "Custom", false, ApiTraits::default()),
            store: self.store.clone(),
            apps: BTreeMap::new(),
        });
        let mut hosted_apps: BTreeMap<SourceAppId, FakeApp> = catalog_apps
            .iter()
            .map(|slug| {
                (
                    SourceAppId::from(slug),
                    FakeApp {
                        api: true,
                        link: false,
                        server: None,
                    },
                )
            })
            .collect();
        for (provider, (api, servers)) in &self.providers {
            hosted_apps.insert(
                SourceAppId::from(provider),
                FakeApp {
                    api: *api,
                    link: false,
                    server: None,
                },
            );
            for server in servers {
                hosted_apps.insert(
                    product_app(provider, server),
                    FakeApp {
                        api: false,
                        link: false,
                        server: None,
                    },
                );
            }
        }
        let hosted = Arc::new(FakeSource {
            info: info(
                HOSTED,
                "Macro",
                false,
                ApiTraits {
                    names_account: true,
                    downloads: true,
                },
            ),
            store: self.store.clone(),
            apps: hosted_apps,
        });
        let sources = SourceSet::new(vec![
            Registered::new(native.clone()).holders(native),
            Registered::new(custom.clone()).servers(custom),
            Registered::new(hosted.clone()).holders(hosted),
        ])
        .unwrap_or_else(|error| panic!("fake set-up: {error}"));

        Connectors::new(
            sources,
            Arc::new(self.catalog(&catalog_apps)),
            Arc::new(self.audit.clone()),
        )
    }

    /// The catalog tables the seed would write for what is set up: GitHub
    /// and the vendor servers on Macro's own source, every other app and the
    /// providers with their products on the hosted source. Where an app is
    /// both, the hosted row serves and the vendor server's is deprecating.
    ///
    /// # Panics
    ///
    /// On a set-up the table refuses: a test set-up mistake.
    fn catalog(&self, catalog_apps: &BTreeSet<ConnectorId>) -> CatalogTable {
        let hosted: BTreeSet<&ConnectorId> =
            catalog_apps.iter().chain(self.providers.keys()).collect();
        let mut rows = vec![IntegrationRow::healthy(
            github(),
            NATIVE,
            SourceAppId::from(&github()),
        )];
        for (slug, _) in &self.overlays {
            let row = IntegrationRow::healthy(slug.clone(), NATIVE, SourceAppId::from(slug));
            rows.push(if hosted.contains(slug) {
                row.with_status(ServingStatus::Deprecating)
            } else {
                row
            });
        }
        for slug in catalog_apps {
            rows.push(IntegrationRow::healthy(
                slug.clone(),
                HOSTED,
                SourceAppId::from(slug),
            ));
        }
        for (provider, (_, servers)) in &self.providers {
            rows.push(IntegrationRow::healthy(
                provider.clone(),
                HOSTED,
                SourceAppId::from(provider),
            ));
            for server in servers {
                rows.push(
                    IntegrationRow::healthy(
                        app(&format!("{provider}_{server}")),
                        HOSTED,
                        product_app(provider, server),
                    )
                    .part_of(provider.clone()),
                );
            }
        }
        for row in &mut rows {
            for change in &self.row_changes {
                change(row);
            }
        }
        CatalogTable::new(self.source_states.clone(), rows)
            .unwrap_or_else(|error| panic!("fake set-up: {error}"))
    }

    /// The services, and the catalog they answer (the same services).
    pub fn build_with_empty_catalog(&self) -> (Connectors, ConnectorCatalog) {
        let connectors = self.build();
        (connectors.clone(), connectors)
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

    /// Every source asked for its holders, in order.
    pub fn holder_asks(&self) -> Vec<SourceId> {
        lock(&self.store).holder_asks.clone()
    }

    /// Every call the built services recorded to their audit sink, oldest
    /// first: API calls, and tool calls through the toolsets they built.
    pub fn audited_calls(&self) -> Vec<integrations_core::served::ServedCall> {
        self.audit.calls()
    }

    /// The audit sink the built services record to, to hand to another
    /// gateway (the egress proxy) in a test.
    pub fn audit_sink(&self) -> integrations_outbound::audit::RecordingAuditSink {
        self.audit.clone()
    }

    fn overlaid(&self, slug: &ConnectorId) -> bool {
        self.overlays.iter().any(|(overlaid, _)| overlaid == slug)
    }

    /// Where `connection` is stored: in the source serving its app.
    fn placement(
        &self,
        connection: &FakeConnection,
        catalog_apps: &BTreeSet<ConnectorId>,
    ) -> Placement {
        let slug = match &connection.key {
            FakeKey::Server(url) => {
                let url = server_url(url);
                let apps = self
                    .overlays
                    .iter()
                    .filter(|(_, at)| *at == url)
                    .map(|(slug, _)| SourceAppId::from(slug))
                    .collect::<Vec<_>>();
                // A server at a built-in vendor server's address is Macro's.
                return Placement {
                    source: if apps.is_empty() { CUSTOM } else { NATIVE },
                    key: ConnectorKey::Server(url),
                    apps,
                    api: false,
                    servers: Vec::new(),
                };
            }
            FakeKey::App(slug) => app(slug),
        };
        let hosted = |api: bool, servers: Vec<String>| Placement {
            source: HOSTED,
            key: ConnectorKey::App(slug.clone()),
            apps: vec![SourceAppId::from(&slug)],
            api,
            servers,
        };
        if slug == github() {
            return Placement {
                source: NATIVE,
                key: ConnectorKey::App(slug.clone()),
                apps: vec![SourceAppId::from(&slug)],
                api: false,
                servers: Vec::new(),
            };
        }
        if let Some((api, servers)) = self.providers.get(&slug) {
            return hosted(*api, servers.clone());
        }
        if catalog_apps.contains(&slug) {
            return hosted(true, Vec::new());
        }
        match self.overlays.iter().find(|(overlaid, _)| *overlaid == slug) {
            Some((_, url)) => Placement {
                source: NATIVE,
                key: ConnectorKey::Server(url.clone()),
                apps: vec![SourceAppId::from(&slug)],
                api: false,
                servers: Vec::new(),
            },
            None => hosted(true, Vec::new()),
        }
    }

    /// The row `connection` is stored as for `user`.
    fn row(
        &self,
        user: &MacroUserIdStr<'static>,
        connection: &FakeConnection,
        catalog_apps: &BTreeSet<ConnectorId>,
    ) -> FakeRow {
        let placement = self.placement(connection, catalog_apps);
        let mut row = FakeRow::new(
            user.clone(),
            placement.source,
            placement.key,
            placement.apps,
            placement.api,
        );
        row.servers = placement.servers;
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

fn github() -> ConnectorId {
    app("github")
}

/// A provider's product as the hosted source lists it.
fn product_app(provider: &ConnectorId, server: &str) -> SourceAppId {
    SourceAppId::parse(&format!("{provider}/{server}"))
        .unwrap_or_else(|error| panic!("fake set-up: {error}"))
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap_or_else(|error| panic!("fake set-up: {error}"))
}

fn server_url(url: &str) -> ServerUrl {
    ServerUrl::parse(url).unwrap_or_else(|error| panic!("fake set-up: {error}"))
}
