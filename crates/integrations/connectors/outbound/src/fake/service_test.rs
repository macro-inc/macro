//! The services through their traits, over fake sources at the `Source`
//! port. Each use case has a case it allows and one it refuses.

use connectors_core::catalog::*;
use connectors_core::models::*;
use connectors_core::ports::*;
use connectors_core::service::*;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use std::sync::Arc;

use crate::fake::source::{FakeRow, FakeSource, FakeStore, SharedStore, lock};
use crate::fake::{FakeConnection, FakeConnectors, FakeOverlays};
use ai_toolset::ToolSet;
use std::collections::HashMap;
use std::sync::Mutex;

type Connectors = connectors_core::service::Connectors<crate::mcp_runtime::RmcpRuntime>;
mod remove_all;

const STRIPE_SERVER: &str = "https://mcp.stripe.com";
const FIGMA_SERVER: &str = "https://mcp.figma.com/mcp";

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
/// connector serves Notion, Linear, Granola and Asana (each with an API),
/// Slack and Stripe; Stripe and Figma are overlaid.
struct World {
    store: SharedStore,
    /// Sources whose listing fails.
    down: Vec<SourceKind>,
    /// Sources that fail to remove a connection.
    removal_down: Vec<SourceKind>,
}

impl World {
    fn new() -> Self {
        Self {
            store: Arc::new(Mutex::new(FakeStore::default())),
            down: Vec::new(),
            removal_down: Vec::new(),
        }
    }

    fn holding(self, row: FakeRow) -> Self {
        lock(&self.store).rows.push(row);
        self
    }

    fn source_down(mut self, kind: SourceKind) -> Self {
        self.down.push(kind);
        self
    }

    fn removal_down(mut self, kind: SourceKind) -> Self {
        self.removal_down.push(kind);
        self
    }

    fn overlays() -> Overlays {
        Overlays::new([
            (app("stripe"), ServerUrl::parse(STRIPE_SERVER).unwrap()),
            (app("figma"), ServerUrl::parse(FIGMA_SERVER).unwrap()),
        ])
    }

    fn source(&self, kind: SourceKind) -> FakeSource {
        let supported = match kind {
            SourceKind::GithubLink => {
                HashMap::from([(ConnectorId::github(), Surfaces::new(true, false))])
            }
            SourceKind::ConnectV2 => ["notion", "linear", "granola", "asana"]
                .into_iter()
                .map(|slug| (app(slug), Surfaces::new(true, true)))
                .chain([
                    (app("slack"), Surfaces::new(true, false)),
                    (app("stripe"), Surfaces::new(true, false)),
                ])
                .collect(),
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
            SourceKind::ConnectV2,
        ]
        .into_iter()
        .map(|kind| -> Arc<dyn Source<McpServer>> {
            let source = self.source(kind);
            let store_down = self.down.contains(&kind);
            let removal_down = self.removal_down.contains(&kind);
            if store_down || removal_down {
                Arc::new(Down {
                    source,
                    store_down,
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
            FakeOverlays(Self::overlays()),
        )
    }

    fn rows(&self) -> Vec<FakeRow> {
        lock(&self.store).rows.clone()
    }
}

/// A source with an outage: its store (listing fails), its removals, or
/// both. The rest still answers.
struct Down {
    source: FakeSource,
    store_down: bool,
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
    ) -> Result<ConnectStep, rootcause::Report> {
        self.source.start_connect(user, key).await
    }

    async fn complete_connect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<SourceConnection<McpServer>, rootcause::Report> {
        self.source.complete_connect(user, app).await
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
    ) -> Result<(), rootcause::Report> {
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
        self.remove(user, key).await
    }
}

fn row(source: SourceKind, key: ConnectorKey) -> FakeRow {
    let api = source == SourceKind::ConnectV2;
    FakeRow::new(user(), source, key, api)
}

fn status_in(listing: &[Connector], key: &ConnectorKey) -> Option<Status> {
    listing
        .iter()
        .find(|connector| connector.key() == key)
        .map(Connector::status)
}

// MCP connections.

#[tokio::test]
async fn a_connector_connection_is_connected() {
    let world = World::new().holding(row(SourceKind::ConnectV2, app_key("linear")));

    let connections = world.connectors().connections(&user()).await.unwrap();

    assert_eq!(connections.status(&app_key("linear")), Status::Connected);
    assert_eq!(connections.handles().count(), 1);
}

#[tokio::test]
async fn tool_loading_answers_without_a_source_that_is_down_but_listing_fails() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("notion")))
        .holding(row(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp"),
        ))
        .source_down(SourceKind::ConnectV2);
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(
        connections.status(&server_key("https://tools.example.com/mcp")),
        Status::Connected
    );
    assert_eq!(connections.status(&app_key("notion")), Status::NotConnected);

    assert!(connectors.list(&user()).await.is_err());
}

#[tokio::test]
async fn the_toolset_lists_each_usable_connections_tools() {
    let mut notion = row(SourceKind::ConnectV2, app_key("notion"));
    notion.name = "Notion".to_owned();
    notion.tools = vec!["search".to_owned()];
    let mut disabled = row(SourceKind::ConnectV2, app_key("asana"));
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
    let world = World::new().holding(row(SourceKind::ConnectV2, app_key("notion")));
    let connectors = world.connectors();
    let connections = connectors.connections(&user()).await.unwrap();
    let scoped = connections.scoped(&Selection::Apps(vec![app("notion")]));

    let permitted = scoped.permit(&app_key("notion")).unwrap();
    let upstream = connectors.upstream(permitted).await.unwrap();

    assert_eq!(upstream.bearer(), Some("fake-token"));
}

#[tokio::test]
async fn an_app_outside_the_selection_is_refused_even_when_connected() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("notion")))
        .holding(row(SourceKind::ConnectV2, app_key("linear")))
        .holding(row(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp"),
        ));
    let connections = world.connectors().connections(&user()).await.unwrap();
    let scoped = connections.scoped(&Selection::Apps(vec![app("notion")]));

    assert_eq!(
        scoped.permit(&app_key("linear")).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert_eq!(
        scoped
            .permit(&server_key("https://tools.example.com/mcp"))
            .unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert_eq!(scoped.handles().count(), 1);
}

#[tokio::test]
async fn a_selected_app_the_owner_has_not_connected_asks_to_connect() {
    let world = World::new();
    let connections = world.connectors().connections(&user()).await.unwrap();
    let scoped = connections.scoped(&Selection::Apps(vec![app("notion")]));

    assert_eq!(
        scoped.permit(&app_key("notion")).unwrap_err(),
        PermitRefused::NotUsable(Status::NotConnected)
    );
}

/// Only the connector, Macro's own GitHub link and servers added by URL
/// count: a native row at an overlaid app's server never does, and is not
/// a server added by URL either.
#[tokio::test]
async fn only_the_connector_github_and_servers_by_url_count() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("linear")))
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(row(SourceKind::Native, server_key(FIGMA_SERVER)))
        .holding(row(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp"),
        ))
        .holding(row(SourceKind::GithubLink, app_key("github")));
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();

    assert_eq!(connections.status(&app_key("linear")), Status::Connected);
    assert_eq!(connections.status(&app_key("github")), Status::Connected);
    assert_eq!(
        connections.status(&server_key("https://tools.example.com/mcp")),
        Status::Connected
    );
    for overlaid in ["stripe", "figma"] {
        assert_eq!(
            connections.status(&app_key(overlaid)),
            Status::NotConnected
        );
    }
    assert_eq!(
        connections.status(&server_key(STRIPE_SERVER)),
        Status::NotConnected
    );
    assert_eq!(connections.handles().count(), 3);

    // Stripe's old native row shows as an app to connect through the
    // connector; Figma, which nothing serves, is not offered.
    let listing = connectors.list(&user()).await.unwrap();
    assert_eq!(
        status_in(&listing, &app_key("stripe")),
        Some(Status::NotConnected)
    );
    assert_eq!(status_in(&listing, &app_key("figma")), None);
    assert_eq!(status_in(&listing, &server_key(FIGMA_SERVER)), None);
}

// API connections.

#[tokio::test]
async fn a_connector_connection_gives_api_access() {
    let world = World::new().holding(row(SourceKind::ConnectV2, app_key("notion")));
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
    let world = World::new().holding(row(SourceKind::ConnectV2, app_key("slack")));
    let connectors = world.connectors();

    // The connector serves Slack without an API.
    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.status(&app_key("slack")), Status::Connected);
    assert!(
        connectors
            .connection(&user(), &app("slack"))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn holders_are_only_users_whose_counted_connection_gives_api() {
    let mut disabled = FakeRow::new(
        MacroUserIdStr::parse_from_str("macro|disabled@example.com").unwrap(),
        SourceKind::ConnectV2,
        app_key("granola"),
        true,
    );
    disabled.enabled = false;
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("granola")))
        .holding(FakeRow::new(
            other_user(),
            SourceKind::Native,
            server_key("https://mcp.granola.ai/mcp"),
            false,
        ))
        .holding(disabled);

    let holders = world.connectors().holders(&app("granola")).await.unwrap();

    let users: Vec<_> = holders.iter().map(|handle| handle.user().clone()).collect();
    assert_eq!(users, vec![user()]);
}

/// A background sync stops whoever `holders` leaves out, so a candidate
/// it cannot resolve fails the call instead of being left out.
#[tokio::test]
async fn holders_fail_when_a_candidates_own_source_is_down() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("granola")))
        .source_down(SourceKind::ConnectV2);

    assert!(world.connectors().holders(&app("granola")).await.is_err());
}

#[tokio::test]
async fn holders_answer_without_a_source_that_holds_none_of_them() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("granola")))
        .source_down(SourceKind::GithubLink)
        .source_down(SourceKind::Native);

    let holders = world.connectors().holders(&app("granola")).await.unwrap();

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
        .holding(row(SourceKind::ConnectV2, app_key("granola")))
        .source_down(SourceKind::GithubLink);
    let connectors = world.connectors();

    let granola = connectors
        .connection(&user(), &app("granola"))
        .await
        .unwrap();
    assert!(granola.is_some());
    assert!(
        connectors
            .connection(&user(), &ConnectorId::github())
            .await
            .is_err()
    );
}

// Managing connections.

#[tokio::test]
async fn removing_github_unlinks_the_account() {
    let world = World::new().holding(row(SourceKind::GithubLink, app_key("github")));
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
    let world = World::new().holding(row(SourceKind::ConnectV2, app_key("notion")));

    let error = world
        .connectors()
        .remove(&user(), &app_key("linear"))
        .await
        .unwrap_err();

    assert!(matches!(error, ConnectorsError::NotFound(key) if key == app_key("linear")));
    assert_eq!(world.rows().len(), 1);
}

/// An overlaid app's old native row is still the user's to remove.
#[tokio::test]
async fn removing_an_overlaid_app_removes_its_old_native_row() {
    let world = World::new().holding(row(SourceKind::Native, server_key(FIGMA_SERVER)));

    world
        .connectors()
        .remove(&user(), &app_key("figma"))
        .await
        .unwrap();

    assert!(world.rows().is_empty());
}

#[tokio::test]
async fn an_empty_name_is_refused() {
    let world = World::new().holding(row(SourceKind::ConnectV2, app_key("notion")));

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
async fn an_overlaid_app_the_connector_does_not_serve_is_not_connectable() {
    let connectors = FakeConnectors::new()
        .with_overlay("figma", FIGMA_SERVER)
        .build();

    assert!(!connectors.connectable(&app("figma")).await.unwrap());
}

#[tokio::test]
async fn connecting_goes_through_the_source_that_counts() {
    let world = World::new();
    let connectors = world.connectors();
    let opened = |ConnectStep::OpenUrl(url): ConnectStep| url.query().unwrap_or_default().to_owned();

    let linear = connectors
        .start_connect(&user(), &app_key("linear"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(linear), "source=ConnectV2&key=linear");

    // An overlaid app the connector serves connects through the connector.
    let stripe = connectors
        .start_connect(&user(), &app_key("stripe"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(stripe), "source=ConnectV2&key=stripe");

    // GitHub stays the account link: its page, not the connector's.
    let github = connectors
        .start_connect(&user(), &app_key("github"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert!(!opened(github).contains("ConnectV2"));

    // Nothing serves an overlaid app the connector does not, or an unknown
    // one.
    for slug in ["figma", "not-an-app"] {
        let refused = connectors
            .start_connect(&user(), &app_key(slug), ConnectingFor::Themselves)
            .await
            .unwrap_err();
        assert!(matches!(refused, ConnectorsError::UnknownApp(_)), "{slug}");
    }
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
            ServerUrl::parse("https://tools.example.com/mcp").unwrap(),
            "Tools",
            AddedBy::Agent,
        )
        .await
        .unwrap();
    assert_eq!(*added.key(), server_key("https://tools.example.com/mcp"));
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

    // The row is Stripe's, not a server added by URL, and only the
    // connector's connection counts for Stripe.
    assert_eq!(*added.key(), app_key("stripe"));
    assert_eq!(added.status(), Status::NotConnected);
}

/// A provider whose client covers several products reaches each as its own
/// MCP server: one connection, every server's tools, named by server.
#[tokio::test]
async fn a_provider_with_several_mcp_servers_gives_every_servers_tools() {
    let mut acme = row(SourceKind::ConnectV2, app_key("linear"));
    acme.name = "Acme".to_owned();
    acme.tools = vec!["search".to_owned()];
    acme.servers = vec!["files".to_owned(), "docs".to_owned()];
    let world = World::new().holding(acme);
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.handles().count(), 1);
    let handles: Vec<McpHandle<McpServer>> = connections.handles().cloned().collect();
    let tools = connectors.toolset(&handles).await;

    let mut names: Vec<String> = tools.catalog().into_iter().map(|tool| tool.name).collect();
    names.sort();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().any(|name| name.contains("files")), "{names:?}");
    assert!(names.iter().any(|name| name.contains("docs")), "{names:?}");
}

/// A connection a call was refused a scope through stays connected and
/// usable, says it needs more access, and connecting it again goes through
/// the connector (a step-up there, merged into the same grant).
#[tokio::test]
async fn a_connection_lacking_a_scope_stays_usable_and_asks_for_more_access() {
    let mut linear = row(SourceKind::ConnectV2, app_key("linear"));
    linear.grant = GrantState::NeedsScope;
    let world = World::new().holding(linear);
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.status(&app_key("linear")), Status::Connected);
    assert_eq!(connections.handles().count(), 1);

    let listing = connectors.list(&user()).await.unwrap();
    let linear = listing
        .iter()
        .find(|connector| *connector.key() == app_key("linear"))
        .unwrap();
    assert!(linear.needs_more_access());
    assert_eq!(linear.status(), Status::Connected);

    let step = connectors
        .start_connect(&user(), &app_key("linear"), ConnectingFor::Themselves)
        .await
        .unwrap();
    let ConnectStep::OpenUrl(url) = step;
    assert_eq!(url.query(), Some("source=ConnectV2&key=linear"));
}

// The shared fake.

#[tokio::test]
async fn the_shared_fake_puts_each_connection_where_the_rules_count_it() {
    let fake = FakeConnectors::new()
        .with_overlay("stripe", STRIPE_SERVER)
        .with_connection(&user(), FakeConnection::app("linear"))
        .with_connection(&user(), FakeConnection::app("stripe").disabled())
        .with_connection(&other_user(), FakeConnection::app("linear"));
    let connectors = fake.build();

    let mine = connectors.connections(&user()).await.unwrap();
    assert_eq!(mine.status(&app_key("linear")), Status::Connected);
    // An overlaid app the connector does not serve is held as its old native
    // row, which no longer counts.
    assert_eq!(mine.status(&app_key("stripe")), Status::NotConnected);
    let theirs = connectors.connections(&other_user()).await.unwrap();
    assert_eq!(theirs.status(&app_key("linear")), Status::Connected);

    let handle = connectors
        .connection(&other_user(), &app("linear"))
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
