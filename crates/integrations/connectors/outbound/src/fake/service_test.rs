//! The services through their traits, over fake sources at the `Source`
//! port. Each use case has a case it allows and one it refuses.

use connectors_core::catalog::*;
use connectors_core::models::*;
use connectors_core::ports::*;
use connectors_core::service::*;
use connectors_core::tokens::CallContext;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use std::sync::Arc;

use crate::fake::source::{FakeRow, FakeSource, FakeStore, SharedStore, lock};
use crate::fake::{FakeConnection, FakeConnectorServiceFlag, FakeConnectors, FakeOverlays};
use ai_toolset::ToolSet;
use std::collections::HashMap;
use std::sync::Mutex;

type Connectors = connectors_core::service::Connectors<crate::mcp_runtime::RmcpRuntime>;
mod remove_all;

const STRIPE_SERVER: &str = "https://mcp.stripe.com";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap()
}

fn other_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn app_key(slug: &str) -> ConnectorKey {
    ConnectorKey::App(app(slug))
}

fn server_key(url: &str) -> ConnectorKey {
    ConnectorKey::Server(ServerUrl::parse(url).unwrap())
}

/// Every source over one table, with the catalog the tests share: the
/// connector service lists Notion, Linear and Asana with an API and Granola
/// and GitHub for MCP only; Stripe is overlaid. The rollout is on unless a
/// test turns it off for a user.
struct World {
    store: SharedStore,
    flags: HashMap<MacroUserIdStr<'static>, Result<bool, String>>,
    /// Sources whose listing fails.
    down: Vec<SourceKind>,
    /// Sources whose catalog (`supports`) fails.
    catalog_down: Vec<SourceKind>,
    /// Sources that fail to remove a connection.
    removal_down: Vec<SourceKind>,
}

impl World {
    fn new() -> Self {
        Self {
            store: Arc::new(Mutex::new(FakeStore::default())),
            flags: HashMap::new(),
            down: Vec::new(),
            catalog_down: Vec::new(),
            removal_down: Vec::new(),
        }
    }

    fn unflagged(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags.insert(user.clone(), Ok(false));
        self
    }

    fn flag_failing(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags
            .insert(user.clone(), Err("flag service down".to_owned()));
        self
    }

    fn holding(self, row: FakeRow) -> Self {
        lock(&self.store).rows.push(row);
        self
    }

    fn source_down(mut self, kind: SourceKind) -> Self {
        self.down.push(kind);
        self
    }

    fn catalog_down(mut self, kind: SourceKind) -> Self {
        self.catalog_down.push(kind);
        self
    }

    fn removal_down(mut self, kind: SourceKind) -> Self {
        self.removal_down.push(kind);
        self
    }

    fn overlays() -> Overlays {
        Overlays::new([(app("stripe"), ServerUrl::parse(STRIPE_SERVER).unwrap())])
    }

    fn source(&self, kind: SourceKind) -> FakeSource {
        let supported = match kind {
            SourceKind::ConnectorService => HashMap::from([
                (app("notion"), Surfaces::new(true, true)),
                (app("linear"), Surfaces::new(true, true)),
                (app("asana"), Surfaces::new(true, true)),
                (app("granola"), Surfaces::new(true, false)),
                (app("github"), Surfaces::new(true, false)),
            ]),
            SourceKind::GithubLink => {
                HashMap::from([(ConnectorId::github(), Surfaces::new(true, false))])
            }
            SourceKind::Native => HashMap::new(),
        };

        FakeSource {
            kind,
            store: self.store.clone(),
            supported,
            overlays: Self::overlays(),
        }
    }

    fn connectors(&self) -> Connectors {
        let sources: Vec<Arc<dyn Source<McpServer>>> = [
            SourceKind::Native,
            SourceKind::GithubLink,
            SourceKind::ConnectorService,
        ]
        .into_iter()
        .map(|kind| -> Arc<dyn Source<McpServer>> {
            let source = self.source(kind);
            let store_down = self.down.contains(&kind);
            let catalog_down = self.catalog_down.contains(&kind);
            let removal_down = self.removal_down.contains(&kind);
            if store_down || catalog_down || removal_down {
                Arc::new(Down {
                    source,
                    store_down,
                    catalog_down,
                    removal_down,
                })
            } else {
                Arc::new(source)
            }
        })
        .collect();

        Connectors::new(
            sources,
            Some(Arc::new(self.source(SourceKind::Native))),
            FakeConnectorServiceFlag(self.flags.clone()),
            FakeOverlays(Self::overlays()),
        )
    }

    fn rows(&self) -> Vec<FakeRow> {
        lock(&self.store).rows.clone()
    }
}

/// A source with an outage: its store (listing fails), its catalog
/// (`supports` fails), its removals, or several. The rest still answers.
struct Down {
    source: FakeSource,
    store_down: bool,
    catalog_down: bool,
    removal_down: bool,
}

#[async_trait::async_trait]
impl Source<McpServer> for Down {
    fn kind(&self) -> SourceKind {
        self.source.kind()
    }

    async fn connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<SourceConnection<McpServer>>, rootcause::Report> {
        if self.store_down {
            return Err(rootcause::report!("store down"));
        }
        self.source.connections(user).await
    }

    async fn supports(&self, app: &ConnectorId) -> Result<Option<Surfaces>, rootcause::Report> {
        if self.catalog_down {
            return Err(rootcause::report!("catalog down"));
        }
        self.source.supports(app).await
    }

    async fn holders(
        &self,
        app: &ConnectorId,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
        self.source.holders(app).await
    }

    async fn start_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        connecting: ConnectingFor,
        surface: Option<ConnectSurface>,
    ) -> Result<ConnectStep, rootcause::Report> {
        self.source
            .start_connect(user, key, connecting, surface)
            .await
    }

    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
        completion: Option<&ConnectCompletion>,
    ) -> Result<Completed<SourceConnection<McpServer>>, rootcause::Report> {
        self.source.complete_connect(user, app, completion).await
    }

    async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        enabled: bool,
    ) -> Result<(), rootcause::Report> {
        self.source.set_enabled(user, key, enabled).await
    }

    async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
        name: &str,
    ) -> Result<(), rootcause::Report> {
        self.source.rename(user, key, name).await
    }

    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<Revocation, rootcause::Report> {
        if self.removal_down {
            return Err(rootcause::report!("revocation down"));
        }
        self.source.remove(user, key).await
    }

    /// Closing fails as removing does while revocation is down.
    async fn close(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ConnectorKey,
    ) -> Result<(), rootcause::Report> {
        self.remove(user, key).await.map(|_| ())
    }
}

/// A row `source` holds for [`user`], with an API where the service lists
/// one for its app.
fn row(source: SourceKind, key: ConnectorKey) -> FakeRow {
    let api = source == SourceKind::ConnectorService
        && [app_key("notion"), app_key("linear"), app_key("asana")].contains(&key);
    FakeRow::new(user(), source, key, api)
}

fn status_in(listing: &[Connector], key: &ConnectorKey) -> Option<Status> {
    listing
        .iter()
        .find(|connector| connector.key() == key)
        .map(Connector::status)
}

const TOOLS_SERVER: &str = "https://tools.example.com/mcp";

// MCP connections and the flag.

#[tokio::test]
async fn a_flagged_users_service_connection_is_connected() {
    let world = World::new().holding(row(SourceKind::ConnectorService, app_key("linear")));

    let connections = world.connectors().connections(&user()).await.unwrap();

    assert_eq!(connections.status(&app_key("linear")), Status::Connected);
    assert_eq!(connections.handles().count(), 1);
}

/// With the rollout off, an app only the service serves is not available:
/// the user's service connection reads as not connected, and the listing
/// offers nothing to connect it with.
#[tokio::test]
async fn an_unflagged_users_service_connection_reads_as_not_connected() {
    let world = World::new()
        .unflagged(&user())
        .holding(row(SourceKind::ConnectorService, app_key("linear")));
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.status(&app_key("linear")), Status::NotConnected);
    assert_eq!(connections.handles().count(), 0);

    let listing = connectors.list(&user()).await.unwrap();
    let linear = listing
        .iter()
        .find(|connector| *connector.key() == app_key("linear"))
        .unwrap();
    assert_eq!(linear.status(), Status::NotConnected);
    assert!(!linear.surfaces().api());
    assert!(
        connectors
            .connection(&user(), &app("linear"))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn a_failed_flag_read_counts_as_off() {
    let world = World::new()
        .flag_failing(&user())
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .holding(row(SourceKind::Native, server_key(TOOLS_SERVER)));

    let connections = world.connectors().connections(&user()).await.unwrap();

    assert_eq!(connections.status(&app_key("linear")), Status::NotConnected);
    assert_eq!(
        connections.status(&server_key(TOOLS_SERVER)),
        Status::Connected
    );
}

#[tokio::test]
async fn tool_loading_answers_without_a_source_that_is_down_but_listing_fails() {
    let world = World::new()
        .holding(row(SourceKind::ConnectorService, app_key("notion")))
        .holding(row(SourceKind::Native, server_key(TOOLS_SERVER)))
        .source_down(SourceKind::ConnectorService);
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(
        connections.status(&server_key(TOOLS_SERVER)),
        Status::Connected
    );
    assert_eq!(connections.status(&app_key("notion")), Status::NotConnected);

    assert!(connectors.list(&user()).await.is_err());
}

#[tokio::test]
async fn the_services_catalog_down_answers_as_if_the_rollout_were_off_for_tool_loading() {
    let world = World::new()
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .holding(row(SourceKind::GithubLink, app_key("github")))
        .holding(row(SourceKind::Native, server_key(TOOLS_SERVER)))
        .catalog_down(SourceKind::ConnectorService);
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.status(&app_key("linear")), Status::NotConnected);
    assert_eq!(connections.status(&app_key("github")), Status::Connected);
    assert_eq!(
        connections.status(&server_key(TOOLS_SERVER)),
        Status::Connected
    );
    assert_eq!(connections.handles().count(), 2);

    // Settings and API lookups must not guess.
    assert!(connectors.list(&user()).await.is_err());
    assert!(
        connectors
            .connection(&user(), &app("linear"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_services_catalog_is_not_asked_for_an_unflagged_user() {
    let world = World::new()
        .unflagged(&user())
        .holding(row(SourceKind::GithubLink, app_key("github")))
        .catalog_down(SourceKind::ConnectorService);
    let connectors = world.connectors();

    assert_eq!(
        status_in(&connectors.list(&user()).await.unwrap(), &app_key("github")),
        Some(Status::Connected)
    );
}

#[tokio::test]
async fn the_toolset_lists_each_usable_connections_tools() {
    let mut notion = row(SourceKind::ConnectorService, app_key("notion"));
    notion.name = "Notion".to_owned();
    notion.tools = vec!["search".to_owned()];
    let mut disabled = row(SourceKind::ConnectorService, app_key("asana"));
    disabled.name = "Asana".to_owned();
    disabled.tools = vec!["tasks".to_owned()];
    disabled.enabled = false;
    let world = World::new().holding(notion).holding(disabled);
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    let handles: Vec<McpHandle<McpServer>> = connections.handles().cloned().collect();
    let tools = connectors.toolset(&handles).await;

    let names: Vec<String> = tools.catalog().into_iter().map(|tool| tool.name).collect();
    assert_eq!(names, vec!["mcp__Notion__search".to_owned()]);
    let answer = ToolSet::<()>::dispatch_tool_call(
        &tools,
        (),
        ai_toolset::RequestContext::new(user()),
        "mcp__Notion__search",
        &serde_json::json!({}),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(answer.to_string().contains("Notion:search"));
}

// The selected-apps permission.

#[tokio::test]
async fn a_selected_app_is_permitted_and_reaches_its_upstream() {
    let world = World::new().holding(row(SourceKind::ConnectorService, app_key("notion")));
    let connectors = world.connectors();
    let connections = connectors.connections(&user()).await.unwrap();
    let scoped = connections.scoped(&Selection::Apps(vec![app("notion")]));

    let permitted = scoped.permit(&app_key("notion")).unwrap();
    let upstream = connectors
        .upstream(permitted, &CallContext::default())
        .await
        .unwrap();

    assert_eq!(upstream.bearer(), Some("fake-token"));
}

#[tokio::test]
async fn an_app_outside_the_selection_is_refused_even_when_connected() {
    let world = World::new()
        .holding(row(SourceKind::ConnectorService, app_key("notion")))
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .holding(row(SourceKind::Native, server_key(TOOLS_SERVER)));
    let connections = world.connectors().connections(&user()).await.unwrap();
    let scoped = connections.scoped(&Selection::Apps(vec![app("notion")]));

    assert_eq!(
        scoped.permit(&app_key("linear")).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert_eq!(
        scoped.permit(&server_key(TOOLS_SERVER)).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert_eq!(scoped.handles().count(), 1);
}

/// An app in scope the owner cannot use is refused with its status, so the
/// caller answers with how to connect it: no source reaches an app without
/// the user's own connection.
#[tokio::test]
async fn a_selected_app_the_owner_cannot_use_asks_to_connect() {
    let held_off = World::new().holding(FakeRow {
        enabled: false,
        ..row(SourceKind::ConnectorService, app_key("asana"))
    });
    for (world, status) in [
        (World::new(), Status::NotConnected),
        (held_off, Status::Disabled),
    ] {
        let connections = world.connectors().connections(&user()).await.unwrap();
        let scoped = connections.scoped(&Selection::Apps(vec![app("asana")]));

        assert_eq!(
            scoped.permit(&app_key("asana")).unwrap_err(),
            PermitRefused::NotUsable(status)
        );
    }
}

/// A native server at an address several overlaid apps share is one
/// connection: an agent given everything is told about it once, while a
/// selected list names each app it was given.
#[tokio::test]
async fn a_server_shared_by_overlaid_apps_is_advertised_once_to_an_agent_given_everything() {
    let connectors = FakeConnectors::new()
        .with_overlay("stripe", STRIPE_SERVER)
        .with_overlay("stripe_payments", STRIPE_SERVER)
        .with_connection(&user(), FakeConnection::app("stripe"))
        .with_connection(&user(), FakeConnection::app("notion"))
        .build();
    let connections = connectors.connections(&user()).await.unwrap();

    assert_eq!(connections.handles().count(), 3);
    assert_eq!(
        connections.destinations(),
        [app_key("notion"), app_key("stripe")]
    );
    let selected = connections.scoped(&Selection::Apps(vec![
        app("stripe"),
        app("stripe_payments"),
    ]));
    assert_eq!(
        selected.destinations(),
        [app_key("stripe"), app_key("stripe_payments")]
    );
}

// API connections.

#[tokio::test]
async fn a_service_connection_gives_api_access() {
    let world = World::new().holding(row(SourceKind::ConnectorService, app_key("notion")));
    let connectors = world.connectors();

    let handle = connectors
        .connection(&user(), &app("notion"))
        .await
        .unwrap()
        .unwrap();
    let response = connectors
        .call(
            &handle,
            ApiRequest {
                method: http::Method::GET,
                url: "https://api.notion.com/v1/users/me".to_owned(),
                headers: http::HeaderMap::new(),
                body: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(response.status, http::StatusCode::OK);
    assert_eq!(lock(&world.store).api_calls.len(), 1);
}

#[tokio::test]
async fn an_mcp_only_connection_gives_no_api_access() {
    let world = World::new()
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(FakeRow::new(
            other_user(),
            SourceKind::ConnectorService,
            app_key("granola"),
            false,
        ));
    let connectors = world.connectors();

    // Stripe counts through its native server, which has no API.
    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.status(&app_key("stripe")), Status::Connected);
    assert!(
        connectors
            .connection(&user(), &app("stripe"))
            .await
            .unwrap()
            .is_none()
    );

    // The service holds Granola as MCP only.
    assert!(
        connectors
            .connection(&other_user(), &app("granola"))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn holders_are_only_users_whose_counted_connection_gives_api() {
    let mcp_only = MacroUserIdStr::parse_from_str("macro|mcp-only@example.com").unwrap();
    let mut disabled = FakeRow::new(
        MacroUserIdStr::parse_from_str("macro|disabled@example.com").unwrap(),
        SourceKind::ConnectorService,
        app_key("linear"),
        true,
    );
    disabled.enabled = false;
    let world = World::new()
        .unflagged(&other_user())
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .holding(FakeRow::new(
            other_user(),
            SourceKind::ConnectorService,
            app_key("linear"),
            true,
        ))
        .holding(FakeRow::new(
            mcp_only,
            SourceKind::ConnectorService,
            app_key("linear"),
            false,
        ))
        .holding(disabled);

    let holders = world.connectors().holders(&app("linear")).await.unwrap();

    let users: Vec<_> = holders.iter().map(|handle| handle.user().clone()).collect();
    assert_eq!(users, vec![user()]);
}

/// A background sync stops whoever `holders` leaves out, so a candidate
/// it cannot resolve fails the call instead of being left out.
#[tokio::test]
async fn holders_fail_when_a_candidates_own_source_is_down() {
    let world = World::new()
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .source_down(SourceKind::ConnectorService);

    assert!(world.connectors().holders(&app("linear")).await.is_err());
}

#[tokio::test]
async fn holders_answer_without_a_source_that_holds_none_of_them() {
    let world = World::new()
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .source_down(SourceKind::GithubLink)
        .source_down(SourceKind::Native);

    let holders = world.connectors().holders(&app("linear")).await.unwrap();

    let users: Vec<_> = holders.iter().map(|handle| handle.user().clone()).collect();
    assert_eq!(users, vec![user()]);
}

/// An app's API connection is read only from the sources that can count for
/// it: the GitHub link (one authentication-service call a user) is never
/// asked about another app, so it being down changes nothing there. It is
/// still asked about GitHub.
#[tokio::test]
async fn an_api_connection_reads_only_the_sources_that_can_count_for_its_app() {
    let world = World::new()
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .source_down(SourceKind::GithubLink);
    let connectors = world.connectors();

    let linear = connectors
        .connection(&user(), &app("linear"))
        .await
        .unwrap();
    assert!(linear.is_some());
    assert!(
        connectors
            .connection(&user(), &ConnectorId::github())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn holders_fail_when_a_candidates_flag_cannot_be_read() {
    let world = World::new()
        .flag_failing(&other_user())
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .holding(FakeRow::new(
            other_user(),
            SourceKind::ConnectorService,
            app_key("linear"),
            true,
        ));

    assert!(world.connectors().holders(&app("linear")).await.is_err());
}

#[tokio::test]
async fn holders_fail_when_the_services_catalog_is_down_for_a_flagged_candidate() {
    let world = World::new()
        .holding(row(SourceKind::ConnectorService, app_key("linear")))
        .catalog_down(SourceKind::ConnectorService);

    assert!(world.connectors().holders(&app("linear")).await.is_err());
}

// Managing connections.

#[tokio::test]
async fn removing_github_unlinks_the_account() {
    let world = World::new()
        .unflagged(&user())
        .holding(row(SourceKind::GithubLink, app_key("github")));
    let connectors = world.connectors();
    assert_eq!(
        status_in(&connectors.list(&user()).await.unwrap(), &app_key("github")),
        Some(Status::Connected)
    );

    connectors
        .remove(&user(), &app_key("github"))
        .await
        .unwrap();

    assert!(world.rows().is_empty());
    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.status(&app_key("github")), Status::NotConnected);
}

#[tokio::test]
async fn removing_an_app_the_user_does_not_hold_is_not_found() {
    let world = World::new().holding(row(SourceKind::ConnectorService, app_key("notion")));

    let error = world
        .connectors()
        .remove(&user(), &app_key("linear"))
        .await
        .unwrap_err();

    assert!(matches!(error, ConnectorsError::NotFound(key) if key == app_key("linear")));
    assert_eq!(world.rows().len(), 1);
}

#[tokio::test]
async fn disabling_an_overlaid_app_disables_its_native_server() {
    let world = World::new().holding(row(SourceKind::Native, server_key(STRIPE_SERVER)));
    let connectors = world.connectors();

    connectors
        .set_enabled(&user(), &app_key("stripe"), false)
        .await
        .unwrap();

    assert!(!world.rows()[0].enabled);
    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.status(&app_key("stripe")), Status::Disabled);
}

#[tokio::test]
async fn an_empty_name_is_refused() {
    let world = World::new().holding(row(SourceKind::ConnectorService, app_key("notion")));

    let error = world
        .connectors()
        .rename(&user(), &app_key("notion"), "  ")
        .await
        .unwrap_err();

    assert!(matches!(error, ConnectorsError::EmptyName));
    assert_eq!(world.rows()[0].name, "notion");
}

#[tokio::test]
async fn catalog_apps_are_connectable_and_unknown_ones_are_not() {
    let connectors = World::new().connectors();

    assert!(connectors.connectable(&app("asana")).await.unwrap());
    assert!(connectors.connectable(&app("github")).await.unwrap());
    assert!(!connectors.connectable(&app("not-an-app")).await.unwrap());
}

#[tokio::test]
async fn an_overlaid_app_is_connectable_without_a_hosted_source_listing_it() {
    let connectors = FakeConnectors::new()
        .with_overlay("figma", "https://mcp.figma.com/mcp")
        .build();

    assert!(connectors.connectable(&app("figma")).await.unwrap());
    assert!(!connectors.connectable(&app("not-an-app")).await.unwrap());
}

#[tokio::test]
async fn connecting_goes_through_the_source_that_counts() {
    let world = World::new().unflagged(&other_user());
    let connectors = world.connectors();
    let opened = |step: ConnectStep| match step {
        ConnectStep::OpenUrl(url) => url.query().unwrap_or_default().to_owned(),
    };

    let flagged = connectors
        .start_connect(&user(), &app_key("linear"), ConnectingFor::Themselves, None)
        .await
        .unwrap();
    assert_eq!(opened(flagged), "source=ConnectorService&key=linear");

    let overlaid = connectors
        .start_connect(&user(), &app_key("stripe"), ConnectingFor::Themselves, None)
        .await
        .unwrap();
    assert_eq!(
        opened(overlaid),
        "source=Native&key=https%3A%2F%2Fmcp.stripe.com"
    );

    // With the rollout off, an app only the service serves is not available.
    for (who, slug) in [(other_user(), "linear"), (user(), "not-an-app")] {
        let refused = connectors
            .start_connect(&who, &app_key(slug), ConnectingFor::Themselves, None)
            .await
            .unwrap_err();
        assert!(matches!(refused, ConnectorsError::UnknownApp(_)));
    }
}

#[tokio::test]
async fn completing_through_the_service_keeps_one_row() {
    let world = World::new().holding(FakeRow {
        enabled: false,
        ..row(SourceKind::ConnectorService, app_key("linear"))
    });
    let connectors = world.connectors();

    let connector = connectors
        .complete_connect(&user(), &app("linear"), None)
        .await
        .unwrap()
        .connection;

    assert_eq!(connector.status(), Status::Connected);
    assert!(connector.surfaces().api());
    let rows = world.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].source, SourceKind::ConnectorService);
}

#[tokio::test]
async fn an_agent_may_add_only_public_https_servers() {
    let connectors = World::new().connectors();

    let refused = connectors
        .add_server(
            &user(),
            ServerUrl::parse("http://tools.example.com/mcp").unwrap(),
            "Tools",
            AddedBy::Agent,
        )
        .await
        .unwrap_err();
    assert!(matches!(refused, ConnectorsError::NonPublicServer(_)));

    let added = connectors
        .add_server(
            &user(),
            ServerUrl::parse(TOOLS_SERVER).unwrap(),
            "Tools",
            AddedBy::Agent,
        )
        .await
        .unwrap();
    assert_eq!(*added.key(), server_key(TOOLS_SERVER));
    assert_eq!(added.status(), Status::Connected);
}

#[tokio::test]
async fn a_server_added_at_an_overlay_address_is_that_app() {
    let connectors = World::new().connectors();

    let added = connectors
        .add_server(
            &user(),
            ServerUrl::parse(STRIPE_SERVER).unwrap(),
            "Stripe",
            AddedBy::User,
        )
        .await
        .unwrap();

    // Not signed in to yet, so the app needs authorizing.
    assert_eq!(*added.key(), app_key("stripe"));
    assert_eq!(added.status(), Status::NeedsReauth);
}

// The shared fake.

#[tokio::test]
async fn the_shared_fake_puts_each_connection_where_the_rules_count_it() {
    let fake = FakeConnectors::new()
        .with_service_app("linear", true)
        .with_overlay("stripe", STRIPE_SERVER)
        .with_connector_service_off(&other_user())
        .with_connection(&user(), FakeConnection::app("linear"))
        .with_connection(&user(), FakeConnection::app("stripe").disabled())
        .with_connection(&other_user(), FakeConnection::app("linear"));
    let connectors = fake.build();

    let mine = connectors.connections(&user()).await.unwrap();
    assert_eq!(mine.status(&app_key("linear")), Status::Connected);
    assert_eq!(mine.status(&app_key("stripe")), Status::Disabled);
    // With the rollout off, their service connection does not count.
    let theirs = connectors.connections(&other_user()).await.unwrap();
    assert_eq!(theirs.status(&app_key("linear")), Status::NotConnected);

    let handle = connectors
        .connection(&user(), &app("linear"))
        .await
        .unwrap()
        .unwrap();
    connectors
        .call(
            &handle,
            ApiRequest {
                method: http::Method::POST,
                url: "https://api.linear.app/graphql".to_owned(),
                headers: http::HeaderMap::new(),
                body: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(fake.api_calls().len(), 1);
}

#[tokio::test]
async fn a_fake_responder_answers_each_call_from_the_call_after_queued_answers() {
    let fake = FakeConnectors::new().with_connection(
        &user(),
        FakeConnection::app("linear")
            .answering_in_turn([ApiResponse {
                status: http::StatusCode::ACCEPTED,
                headers: http::HeaderMap::new(),
                body: "queued".to_owned(),
            }])
            .answering_with(|call| ApiResponse {
                status: http::StatusCode::OK,
                headers: http::HeaderMap::new(),
                body: format!("{} {}", call.method, call.url),
            }),
    );
    let connectors = fake.build();
    let handle = connectors
        .connection(&user(), &app("linear"))
        .await
        .unwrap()
        .unwrap();
    let get = |path: &str| ApiRequest {
        method: http::Method::GET,
        url: format!("https://api.linear.app/{path}"),
        headers: http::HeaderMap::new(),
        body: None,
    };

    let first = connectors.call(&handle, get("a")).await.unwrap();
    let second = connectors.call(&handle, get("b")).await.unwrap();

    assert_eq!(first.body, "queued");
    assert_eq!(second.body, "GET https://api.linear.app/b");
}

#[tokio::test]
async fn a_fake_account_switch_is_another_credential_and_a_disable_disconnects() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&user(), FakeConnection::app("linear").with_account("first"));
    let connectors = fake.build();
    let before = connectors
        .connection(&user(), &app("linear"))
        .await
        .unwrap()
        .unwrap();
    let again = connectors
        .connection(&user(), &app("linear"))
        .await
        .unwrap()
        .unwrap();
    assert!(before.uses_same_credential(&again));

    fake.accounts().switch(&user(), "linear", "second");
    let switched = connectors
        .connection(&user(), &app("linear"))
        .await
        .unwrap()
        .unwrap();
    assert!(!before.uses_same_credential(&switched));

    fake.accounts().disable(&user(), "linear");
    assert!(
        connectors
            .connection(&user(), &app("linear"))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn a_fake_connection_naming_no_account_has_no_credential_identity() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_catalog_app("attio")
        .with_connection(&user(), FakeConnection::app("attio").naming_no_account())
        .with_connection(&other_user(), FakeConnection::app("linear"));
    let connectors = fake.build();

    let opaque = connectors
        .connection(&user(), &app("attio"))
        .await
        .unwrap()
        .unwrap();
    let named = connectors
        .connection(&other_user(), &app("linear"))
        .await
        .unwrap()
        .unwrap();

    assert!(!opaque.has_credential_identity());
    assert!(!opaque.downloads_bytes());
    assert!(!opaque.uses_same_credential(&opaque));
    assert!(named.has_credential_identity());
    assert!(named.downloads_bytes());
}
