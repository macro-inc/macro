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
use crate::fake::{FakeConnection, FakeConnectors, FakeOverlays, FakeRolloutFlags};
use ai_toolset::ToolSet;
use std::collections::HashMap;
use std::sync::Mutex;

type Connectors = connectors_core::service::Connectors<crate::mcp_runtime::RmcpRuntime>;
mod composio;
mod connect_v2;
mod nango;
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

/// Every source over one table, with the catalog the tests share:
/// Pipedream lists Notion, Linear, Granola and Asana; Stripe is overlaid;
/// the connector serves Linear (with an API), Slack and Stripe; Nango has
/// integrations for Slack (which the connector serves) and Microsoft Teams;
/// Composio has auth configs for Notion, Asana and Slack.
struct World {
    store: SharedStore,
    /// Users on the rollout flags, or whose flag read fails.
    flags: HashMap<MacroUserIdStr<'static>, Result<RolloutFlags, String>>,
    /// Sources whose listing fails.
    down: Vec<SourceKind>,
    /// Sources that fail to remove a connection.
    removal_down: Vec<SourceKind>,
    /// Sources whose catalog (`supports`) fails while their store answers.
    catalog_down: Vec<SourceKind>,
}

impl World {
    fn new() -> Self {
        Self {
            store: Arc::new(Mutex::new(FakeStore::default())),
            flags: HashMap::new(),
            down: Vec::new(),
            removal_down: Vec::new(),
            catalog_down: Vec::new(),
        }
    }

    fn holding(self, row: FakeRow) -> Self {
        lock(&self.store).rows.push(row);
        self
    }

    /// `user` is on `connect-v2` only: Nango doesn't count for them.
    fn flagged(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags.insert(
            user.clone(),
            Ok(RolloutFlags {
                connect_v2: true,
                nango: false,
                composio: false,
            }),
        );
        self
    }

    /// `user` is on `connect-v2` and `nango`: Nango counts for them.
    fn nango_flagged(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags.insert(
            user.clone(),
            Ok(RolloutFlags {
                connect_v2: true,
                nango: true,
                composio: false,
            }),
        );
        self
    }

    /// `user` is on `connect-v2` and `composio`: Composio counts for them.
    fn composio_flagged(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags.insert(
            user.clone(),
            Ok(RolloutFlags {
                connect_v2: true,
                nango: false,
                composio: true,
            }),
        );
        self
    }

    /// `user` is on all three flags.
    fn all_flagged(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags.insert(
            user.clone(),
            Ok(RolloutFlags {
                connect_v2: true,
                nango: true,
                composio: true,
            }),
        );
        self
    }

    fn flag_failing(mut self, user: &MacroUserIdStr<'static>) -> Self {
        self.flags
            .insert(user.clone(), Err("the flag service is down".to_owned()));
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
            SourceKind::Pipedream => ["notion", "linear", "granola", "asana", "google_drive"]
                .into_iter()
                .map(|slug| (app(slug), Surfaces::new(true, true)))
                .collect(),
            SourceKind::GithubLink => {
                HashMap::from([(ConnectorId::github(), Surfaces::new(true, false))])
            }
            SourceKind::ConnectV2 => HashMap::from([
                (app("linear"), Surfaces::new(true, true)),
                (app("slack"), Surfaces::new(true, false)),
                (app("stripe"), Surfaces::new(true, false)),
                (app("google"), Surfaces::new(true, true)),
            ]),
            SourceKind::Nango => ["slack", "microsoft_teams"]
                .into_iter()
                .map(|slug| (app(slug), Surfaces::new(true, true)))
                .collect(),
            SourceKind::Composio => ["notion", "asana", "slack", "microsoft_teams"]
                .into_iter()
                .map(|slug| (app(slug), Surfaces::new(true, true)))
                .collect(),
            SourceKind::Native => HashMap::new(),
        };
        // Google is one provider whose products are its MCP servers.
        let servers = match kind {
            SourceKind::ConnectV2 => HashMap::from([(
                app("google"),
                ["drive", "docs", "sheets"].map(str::to_owned).to_vec(),
            )]),
            _ => HashMap::new(),
        };

        FakeSource {
            kind,
            store: self.store.clone(),
            supported,
            overlays: Self::overlays(),
            servers,
        }
    }

    fn connectors(&self) -> Connectors {
        let sources: Vec<Arc<dyn Source<McpServer>>> = [
            SourceKind::Native,
            SourceKind::GithubLink,
            SourceKind::Pipedream,
            SourceKind::ConnectV2,
            SourceKind::Nango,
            SourceKind::Composio,
        ]
        .into_iter()
        .map(|kind| -> Arc<dyn Source<McpServer>> {
            let source = self.source(kind);
            let store_down = self.down.contains(&kind);
            let removal_down = self.removal_down.contains(&kind);
            let catalog_down = self.catalog_down.contains(&kind);
            if store_down || removal_down || catalog_down {
                Arc::new(Down {
                    source,
                    store_down,
                    removal_down,
                    catalog_down,
                })
            } else {
                Arc::new(source)
            }
        })
        .collect();

        Connectors::new(
            sources,
            Some(Arc::new(self.source(SourceKind::Native))),
            FakeRolloutFlags(self.flags.clone()),
            FakeOverlays(Self::overlays()),
            Self::nango(),
            Self::composio(),
        )
    }

    fn composio() -> ComposioApps {
        ComposioApps::new([
            app("notion"),
            app("asana"),
            app("slack"),
            app("microsoft_teams"),
        ])
    }

    fn nango() -> NangoApps {
        NangoApps::new([app("slack"), app("microsoft_teams")])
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
    catalog_down: bool,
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

    async fn provider_of(
        &self,
        app: &ConnectorId,
    ) -> Result<Option<ConnectorId>, rootcause::Report> {
        self.source.provider_of(app).await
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
    let api = matches!(
        source,
        SourceKind::Pipedream | SourceKind::ConnectV2 | SourceKind::Nango | SourceKind::Composio
    );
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
async fn a_pipedream_connection_is_connected() {
    let world = World::new().holding(row(SourceKind::Pipedream, app_key("linear")));

    let connections = world.connectors().connections(&user()).await.unwrap();

    assert_eq!(connections.status(&app_key("linear")), Status::Connected);
    assert_eq!(connections.handles().count(), 1);
}

#[tokio::test]
async fn tool_loading_answers_without_a_source_that_is_down_but_listing_fails() {
    let world = World::new()
        .holding(row(SourceKind::Pipedream, app_key("notion")))
        .holding(row(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp"),
        ))
        .source_down(SourceKind::Pipedream);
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
    let mut notion = row(SourceKind::Pipedream, app_key("notion"));
    notion.name = "Notion".to_owned();
    notion.tools = vec!["search".to_owned()];
    let mut disabled = row(SourceKind::Pipedream, app_key("asana"));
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
    let world = World::new().holding(row(SourceKind::Pipedream, app_key("notion")));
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
        .holding(row(SourceKind::Pipedream, app_key("notion")))
        .holding(row(SourceKind::Pipedream, app_key("linear")))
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

/// The scoping headers an upstream carries, as (user, app).
fn scope_of(upstream: &Upstream) -> (Option<&str>, Option<&str>) {
    let header = |name: &str| {
        upstream
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
    };
    (header("x-pd-external-user-id"), header("x-pd-app-slug"))
}

/// An app in scope whose counted source scopes a call by user and app
/// (Pipedream) is addressed for an owner who has not connected it, or has
/// turned it off, so a sandbox can list its tools; the proof says it is not
/// connected.
#[tokio::test]
async fn an_unconnected_app_whose_source_addresses_any_user_is_permitted_for_listing() {
    let held_off = World::new().holding(FakeRow {
        enabled: false,
        ..row(SourceKind::Pipedream, app_key("asana"))
    });
    for world in [World::new(), held_off] {
        let connectors = world.connectors();
        let connections = connectors.connections(&user()).await.unwrap();
        let scoped = connections.scoped(&Selection::Apps(vec![app("asana")]));

        assert!(matches!(
            scoped.permit(&app_key("asana")).unwrap_err(),
            PermitRefused::NotUsable(_)
        ));
        let permitted = scoped.permit_unconnected(&app_key("asana")).unwrap();
        assert!(!permitted.is_connected());
        let upstream = connectors.upstream(permitted).await.unwrap();

        assert_eq!(scope_of(&upstream), (Some(user().as_ref()), Some("asana")));
    }
}

/// An app outside the agent's scope is never addressed, connected or not.
#[tokio::test]
async fn an_unconnected_app_outside_the_scope_is_never_permitted() {
    let world = World::new().holding(row(SourceKind::Pipedream, app_key("notion")));
    let connections = world.connectors().connections(&user()).await.unwrap();
    let scoped = connections.scoped(&Selection::Apps(vec![app("asana")]));

    for slug in ["notion", "linear"] {
        assert_eq!(
            scoped.permit_unconnected(&app_key(slug)).unwrap_err(),
            PermitRefused::OutOfScope
        );
    }
}

/// An app whose counted source reaches it only through the user's own
/// connection is not addressed: an overlaid app's native server and the
/// GitHub link. The caller keeps the connect prompt.
#[tokio::test]
async fn an_unconnected_app_whose_source_needs_a_connection_is_not_addressed() {
    let connectors = World::new().connectors();
    let connections = connectors.connections(&user()).await.unwrap();

    for slug in ["stripe", "github"] {
        let permitted = connections.permit_unconnected(&app_key(slug)).unwrap();
        assert!(!permitted.is_connected());

        assert!(
            matches!(
                connectors.upstream(permitted).await,
                Err(ConnectorsError::NotFound(key)) if key == app_key(slug)
            ),
            "{slug} must not be addressed without a connection"
        );
    }
}

/// A server added by URL is never addressed without its row, and an app the
/// owner can use is permitted as connected.
#[tokio::test]
async fn permitting_unconnected_never_widens_a_server_or_weakens_a_connection() {
    let world = World::new().holding(row(SourceKind::Pipedream, app_key("notion")));
    let connectors = world.connectors();
    let connections = connectors.connections(&user()).await.unwrap();

    assert_eq!(
        connections
            .permit_unconnected(&server_key("https://tools.example.com/mcp"))
            .unwrap_err(),
        PermitRefused::NotUsable(Status::NotConnected)
    );
    let notion = connections.permit_unconnected(&app_key("notion")).unwrap();
    assert!(notion.is_connected());
    assert_eq!(
        connectors.upstream(notion).await.unwrap().bearer(),
        Some("fake-token")
    );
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
async fn a_pipedream_connection_gives_api_access() {
    let world = World::new().holding(row(SourceKind::Pipedream, app_key("notion")));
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
    let world = World::new().holding(row(SourceKind::Native, server_key(STRIPE_SERVER)));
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
}

#[tokio::test]
async fn holders_are_only_users_whose_counted_connection_gives_api() {
    let mut disabled = FakeRow::new(
        MacroUserIdStr::parse_from_str("macro|disabled@example.com").unwrap(),
        SourceKind::Pipedream,
        app_key("granola"),
        true,
    );
    disabled.enabled = false;
    let world = World::new()
        .holding(row(SourceKind::Pipedream, app_key("granola")))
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
        .holding(row(SourceKind::Pipedream, app_key("granola")))
        .source_down(SourceKind::Pipedream);

    assert!(world.connectors().holders(&app("granola")).await.is_err());
}

#[tokio::test]
async fn holders_answer_without_a_source_that_holds_none_of_them() {
    let world = World::new()
        .holding(row(SourceKind::Pipedream, app_key("granola")))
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
        .holding(row(SourceKind::Pipedream, app_key("granola")))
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
    let world = World::new().holding(row(SourceKind::Pipedream, app_key("notion")));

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
    let world = World::new().holding(row(SourceKind::Pipedream, app_key("notion")));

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
    let world = World::new();
    let connectors = world.connectors();
    let opened = |step: ConnectStep| match step {
        ConnectStep::OpenUrl(url) => url.query().unwrap_or_default().to_owned(),
        ConnectStep::EmbeddedDialog { .. } | ConnectStep::NangoConnect { .. } => {
            panic!("fake sources open URLs")
        }
    };

    let hosted = connectors
        .start_connect(&user(), &app_key("linear"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(hosted), "source=Pipedream&key=linear");

    let overlaid = connectors
        .start_connect(&user(), &app_key("stripe"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(
        opened(overlaid),
        "source=Native&key=https%3A%2F%2Fmcp.stripe.com"
    );

    let unknown = connectors
        .start_connect(&user(), &app_key("not-an-app"), ConnectingFor::Themselves)
        .await
        .unwrap_err();
    assert!(matches!(unknown, ConnectorsError::UnknownApp(_)));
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

    // Not signed in to yet, so the app needs authorizing.
    assert_eq!(*added.key(), app_key("stripe"));
    assert_eq!(added.status(), Status::NeedsReauth);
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
    assert_eq!(mine.status(&app_key("stripe")), Status::Disabled);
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

// Who serves each connection.

fn provider_in(listing: &[Connector], key: &ConnectorKey) -> Option<Provider> {
    listing
        .iter()
        .find(|connector| connector.key() == key)
        .map(Connector::provider)
}

#[tokio::test]
async fn the_listing_names_who_serves_each_connection_with_the_flag_off() {
    let world = World::new()
        .holding(row(SourceKind::Pipedream, app_key("linear")))
        .holding(row(SourceKind::GithubLink, app_key("github")))
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(row(
            SourceKind::Native,
            server_key("https://mcp.example.com/mcp"),
        ));

    let listing = world.connectors().list(&user()).await.unwrap();

    assert_eq!(
        provider_in(&listing, &app_key("linear")),
        Some(Provider::Pipedream)
    );
    assert_eq!(
        provider_in(&listing, &app_key("github")),
        Some(Provider::Macro)
    );
    // A built-in directory app (a native row at its overlay) is Macro's: Macro
    // runs the sign-in and holds the grant. Only a server added by URL is
    // the user's own.
    assert_eq!(
        provider_in(&listing, &app_key("stripe")),
        Some(Provider::Macro)
    );
    assert_eq!(
        provider_in(&listing, &server_key("https://mcp.example.com/mcp")),
        Some(Provider::Custom)
    );
}

#[tokio::test]
async fn a_built_in_directory_connection_is_macros_with_the_flag_on_too() {
    let world = World::new()
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(row(
            SourceKind::Native,
            server_key("https://mcp.example.com/mcp"),
        ))
        .flagged(&user());

    let listing = world.connectors().list(&user()).await.unwrap();

    // Flag on, the native row at Stripe's overlay lists as a server (rule
    // 5), but the user connected it from the directory, not by its URL.
    assert_eq!(
        provider_in(&listing, &server_key(STRIPE_SERVER)),
        Some(Provider::Macro)
    );
    assert_eq!(
        provider_in(&listing, &server_key("https://mcp.example.com/mcp")),
        Some(Provider::Custom)
    );
}

#[tokio::test]
async fn the_listing_names_macro_connect_and_nango_with_both_flags_on() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("linear")))
        .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
        // Held through Nango while the connector, above it, serves Slack:
        // not connected, and connecting it goes through the connector.
        .holding(row(SourceKind::Nango, app_key("slack")))
        .nango_flagged(&user());

    let listing = world.connectors().list(&user()).await.unwrap();

    assert_eq!(
        provider_in(&listing, &app_key("linear")),
        Some(Provider::Macro)
    );
    assert_eq!(
        provider_in(&listing, &app_key("microsoft_teams")),
        Some(Provider::Nango)
    );
    assert_eq!(
        status_in(&listing, &app_key("slack")),
        Some(Status::NotConnected)
    );
    assert_eq!(
        provider_in(&listing, &app_key("slack")),
        Some(Provider::Macro)
    );
}

#[tokio::test]
async fn served_by_follows_the_rules_for_apps_nobody_holds() {
    let apps = [
        app("linear"),
        app("slack"),
        app("microsoft_teams"),
        app("stripe"),
        app("github"),
        app("unknown_app"),
    ];

    let off = World::new()
        .connectors()
        .providers(&user(), &apps)
        .await
        .unwrap();
    let on = World::new()
        .nango_flagged(&user())
        .connectors()
        .providers(&user(), &apps)
        .await
        .unwrap();

    assert_eq!(off.get(&app("linear")), Some(&Provider::Pipedream));
    // Overlaid: Macro's built-in directory, never a server added by URL.
    assert_eq!(off.get(&app("stripe")), Some(&Provider::Macro));
    assert_eq!(off.get(&app("github")), Some(&Provider::Macro));
    assert_eq!(on.get(&app("linear")), Some(&Provider::Macro));
    assert_eq!(on.get(&app("stripe")), Some(&Provider::Macro));
    // The connector is above Nango for Slack.
    assert_eq!(on.get(&app("slack")), Some(&Provider::Macro));
    assert_eq!(on.get(&app("microsoft_teams")), Some(&Provider::Nango));
    assert_eq!(on.get(&app("github")), Some(&Provider::Macro));
    // Nothing serves it with the flag on.
    assert_eq!(on.get(&app("unknown_app")), None);
}
