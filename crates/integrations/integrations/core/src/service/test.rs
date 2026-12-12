//! The services over a set of in-memory sources (`alpha`, `beta`, `gamma`,
//! `servers`): where connects go, what lists, what browsing shows, who is
//! asked for holders. No vendor is named.

use super::*;
use crate::models::Status;
use crate::serving::fixture::CatalogFixture;
use crate::serving::{NoticeKind, ServingStatus};
use crate::source::{SourceConnection, SourceSet};
use crate::test_support::*;

type TestConnectors = Connectors<CountingRuntime>;

/// The sources of every test: alpha and beta plain, gamma with holders,
/// servers keeping servers added by URL.
struct World {
    alpha: Arc<FakeSource>,
    beta: Arc<FakeSource>,
    gamma: Arc<FakeSource>,
    servers: Arc<FakeSource>,
}

impl World {
    fn new() -> Self {
        Self {
            alpha: FakeSource::new(ALPHA),
            beta: FakeSource::new(BETA),
            gamma: FakeSource::new(GAMMA),
            servers: FakeSource::new(SERVERS),
        }
    }

    fn with_alpha(mut self, alpha: Arc<FakeSource>) -> Self {
        self.alpha = alpha;
        self
    }

    fn connectors(&self, table: CatalogTable) -> TestConnectors {
        let sources = SourceSet::new(vec![
            Registered::new(self.alpha.clone() as Arc<dyn crate::source::Source<NoSession>>),
            Registered::new(self.beta.clone() as _),
            Registered::new(self.gamma.clone() as _).holders(self.gamma.clone() as _),
            Registered::new(self.servers.clone() as _).servers(self.servers.clone() as _),
        ])
        .unwrap();
        Connectors::new(sources, Arc::new(table), Arc::new(NoAudit))
    }
}

/// `one` serves on alpha and is deprecating on beta; `suite` serves on
/// gamma with its `files` endpoint; `old` serves nowhere.
fn catalog() -> CatalogTable {
    CatalogFixture::default()
        .serving("one", ALPHA, "one-a")
        .deprecating("one", BETA, "one-b")
        .serving("suite", GAMMA, "suite")
        .serving("files", GAMMA, "suite/files")
        .part_of("suite")
        .deprecated("old", BETA, "old-b")
        .copy("Retired")
        .build()
}

fn world() -> World {
    let world = World::new();
    world.alpha.listing(&["one-a"]);
    world.beta.listing(&["one-b", "old-b"]);
    world.gamma.listing(&["suite", "suite/files"]);
    world
}

#[test]
fn a_sources_refusal_answers_as_the_error_it_means() {
    let refused =
        |refusal: SourceRefusal| refusal_error(rootcause::Report::new(refusal).into_dynamic());

    assert!(matches!(
        refused(SourceRefusal::NotFound(app_key("one"))),
        ConnectorsError::NotFound(key) if key == app_key("one")
    ));
    assert!(matches!(
        refused(SourceRefusal::NeedsReauth(app_key("one"))),
        ConnectorsError::NeedsReauth(key) if key == app_key("one")
    ));
    assert!(matches!(
        refused(SourceRefusal::NeedsScope(app_key("one"))),
        ConnectorsError::NeedsReauth(_)
    ));
    assert!(matches!(
        refused(SourceRefusal::Unsupported(app_key("one"))),
        ConnectorsError::UnknownApp(slug) if slug == app("one")
    ));
    assert!(matches!(
        refused(SourceRefusal::Unsupported(server_key(
            "https://tools.example.com/mcp"
        ))),
        ConnectorsError::NotFound(_)
    ));
    assert!(matches!(
        refused(SourceRefusal::NonPublic(server("http://10.0.0.1/mcp"))),
        ConnectorsError::NonPublicServer(_)
    ));
    assert!(matches!(
        refused(SourceRefusal::EmptyName),
        ConnectorsError::EmptyName
    ));
    assert!(matches!(
        refusal_error(rootcause::report!("vendor down")),
        ConnectorsError::Internal(_)
    ));
}

/// A new connection goes to the serving row's source, as its source app;
/// an endpoint of another integration connects that integration; an app no
/// row serves is unknown.
#[tokio::test]
async fn a_connect_goes_to_the_serving_row() {
    let world = world();
    let connectors = world.connectors(catalog());
    let user = user();

    for (key, source, expected) in [
        (app_key("one"), &world.alpha, "connect app:one-a"),
        (app_key("files"), &world.gamma, "connect app:suite"),
    ] {
        connectors
            .start_connect(&user, &key, ConnectingFor::Themselves)
            .await
            .unwrap();
        assert_eq!(source.calls().last().map(String::as_str), Some(expected));
    }
    assert!(world.beta.calls().is_empty());
    assert!(matches!(
        connectors
            .start_connect(&user, &app_key("old"), ConnectingFor::Themselves)
            .await,
        Err(ConnectorsError::UnknownApp(_))
    ));
}

/// A server goes to the source already holding it, else the server
/// directory.
#[tokio::test]
async fn a_server_connect_goes_to_its_holder_else_the_directory() {
    let world = world();
    let url = "https://tools.example.com/mcp";
    world.beta.holding(user(), server_connection("held", url));
    let connectors = world.connectors(catalog());

    connectors
        .start_connect(&user(), &server_key(url), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(world.beta.calls(), vec![format!("connect server:{url}")]);

    let other = "https://other.example.com/mcp";
    connectors
        .start_connect(&user(), &server_key(other), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(
        world.servers.calls(),
        vec![format!("connect server:{other}")]
    );
}

/// A source that connects only the signed-in account refuses a managed
/// one, answered with the key asked for.
#[tokio::test]
async fn a_signed_in_only_source_refuses_a_managed_account() {
    let world = world().with_alpha(FakeSource::signed_in_only(ALPHA));
    world.alpha.listing(&["one-a"]);
    let connectors = world.connectors(catalog());

    let answer = connectors
        .start_connect(&user(), &app_key("one"), ConnectingFor::ManagedAccount)
        .await;
    assert!(matches!(
        answer,
        Err(ConnectorsError::SignedInAccountOnly(key)) if key == app_key("one")
    ));
    assert!(
        connectors
            .start_connect(&user(), &app_key("one"), ConnectingFor::Themselves)
            .await
            .is_ok()
    );
}

/// The listing: a counted connection with its row's notices, provider and
/// icon; a connection at a retired row as must-reconnect and not
/// connectable; a server added by URL with its own icon.
#[tokio::test]
async fn the_listing_shows_notices_providers_icons_and_connectability() {
    let world = world();
    let url = "https://tools.example.com/mcp";
    world.beta.holding(
        user(),
        connection("one on beta", app_key("one"), &["one-b"]),
    );
    world
        .beta
        .holding(user(), connection("old", app_key("old"), &["old-b"]));
    world
        .servers
        .holding(user(), server_connection("mine", url));
    let connectors = world.connectors(catalog());

    let listing = connectors.list(&user()).await.unwrap();
    let find = |key: &ConnectorKey| {
        listing
            .iter()
            .find(|connector| connector.key() == key)
            .unwrap()
    };

    let one = find(&app_key("one"));
    assert_eq!(one.status(), Status::Connected);
    assert!(one.connectable());
    assert_eq!(one.provider().name, "beta");
    assert_eq!(
        one.notices()
            .iter()
            .map(|notice| notice.kind)
            .collect::<Vec<_>>(),
        vec![NoticeKind::UpgradeAvailable]
    );
    assert_eq!(one.icon_url(), Some("https://icons.example.com/one-b.png"));

    let old = find(&app_key("old"));
    assert_eq!(old.status(), Status::NeedsReauth);
    assert!(!old.connectable());
    assert_eq!(old.notices()[0].kind, NoticeKind::MustReconnect);
    assert_eq!(old.notices()[0].message.as_deref(), Some("Retired"));

    let mine = find(&server_key(url));
    assert_eq!(mine.status(), Status::Connected);
    assert_eq!(mine.icon_url(), Some("https://icons.example.com/mine.png"));
    assert_eq!(mine.provider().name, "servers");
    assert_eq!(listing.len(), 3);
}

/// A store being down fails the listing, but tool loading answers without
/// it.
#[tokio::test]
async fn a_source_down_fails_the_listing_not_tool_loading() {
    let world = world();
    world
        .alpha
        .holding(user(), connection("one", app_key("one"), &["one-a"]));
    *world.beta.down.lock().unwrap() = true;
    let connectors = world.connectors(catalog());

    assert!(connectors.list(&user()).await.is_err());
    let connections = connectors.connections(&user(), Actor::User).await.unwrap();
    assert_eq!(connections.status(&app_key("one")), Status::Connected);
}

/// Browsing: one entry per integration by name, an endpoint never alone, a
/// degraded serving source as available with an outage, and an integration
/// served nowhere left out.
#[tokio::test]
async fn browsing_lists_each_integration_once_with_its_availability() {
    let world = world();
    let connectors = world.connectors(browsed());

    let page = connectors.search(&user(), None, None, None).await.unwrap();
    let ids: Vec<&str> = page.apps.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, vec!["one", "suite"]);
    assert!(!page.incomplete);

    let one = &page.apps[0];
    assert_eq!(one.name, "one-a app");
    assert_eq!(one.availability, Availability::Available);
    assert_eq!(one.notices[0].kind, NoticeKind::Outage);
    assert_eq!(one.notices[0].message.as_deref(), Some("Slow today"));
    assert_eq!(one.provider.name, "alpha");
    assert!(
        one.surfaces
            .is_some_and(|surfaces| surfaces.mcp() && surfaces.api())
    );
    assert!(
        connectors
            .inspect(&user(), &app("old"))
            .await
            .unwrap()
            .is_none()
    );
}

/// An integration served nowhere is still listed, unavailable with its
/// copy, to a user who holds a connection to it.
#[tokio::test]
async fn an_unserved_integration_is_listed_to_its_holders() {
    let world = world();
    world
        .beta
        .holding(user(), connection("old", app_key("old"), &["old-b"]));
    let connectors = world.connectors(browsed());

    let page = connectors.search(&user(), None, None, None).await.unwrap();
    let ids: Vec<&str> = page.apps.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, vec!["old", "one", "suite"]);
    let old = &page.apps[0];
    assert_eq!(old.availability, Availability::Unavailable);
    assert_eq!(old.notices[0].kind, NoticeKind::Unavailable);
    assert_eq!(old.notices[0].message.as_deref(), Some("Retired"));

    let inspected = connectors
        .inspect(&user(), &app("old"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(inspected.app.availability, Availability::Unavailable);
}

/// The catalog's name and description of an integration win over its
/// source's, and search finds it by a word of the description, after the
/// apps found by name.
#[tokio::test]
async fn browsing_names_an_integration_as_the_catalog_does() {
    let world = world();
    let catalog = CatalogFixture::default()
        .serving("one", ALPHA, "one-a")
        .serving("suite", GAMMA, "suite")
        .serving("files", GAMMA, "suite/files")
        .part_of("suite")
        .named(
            "suite",
            "Suite Files & Sheets",
            Some("Spreadsheets and files in one account."),
        )
        .named("one", "Uno", Some("Works with Suite."))
        .build();
    let connectors = world.connectors(catalog);

    let page = connectors.search(&user(), None, None, None).await.unwrap();
    let names: Vec<(&str, Option<&str>)> = page
        .apps
        .iter()
        .map(|entry| (entry.name.as_str(), entry.description.as_deref()))
        .collect();
    assert_eq!(
        names,
        vec![
            (
                "Suite Files & Sheets",
                Some("Spreadsheets and files in one account.")
            ),
            ("Uno", Some("Works with Suite.")),
        ]
    );
    // Its source's icon, as Macro sets none.
    assert!(page.apps[0].icon_url.is_some());

    let found = |query: &'static str| {
        let connectors = &connectors;
        async move {
            connectors
                .search(&user(), Some(query), None, None)
                .await
                .unwrap()
                .apps
                .into_iter()
                .map(|entry| entry.id.to_string())
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(found("spreadsheet").await, vec!["suite"]);
    assert_eq!(found("suite").await, vec!["suite", "one"]);
    assert!(found("readsheet").await.is_empty());
}

/// One integration served on a degraded source, a suite with an endpoint,
/// and one served nowhere.
fn browsed() -> CatalogTable {
    CatalogFixture::default()
        .source(ALPHA, ServingStatus::Degraded, Some("Slow today"))
        .serving("one", ALPHA, "one-a")
        .deprecating("one", BETA, "one-b")
        .serving("suite", GAMMA, "suite")
        .serving("files", GAMMA, "suite/files")
        .part_of("suite")
        .deprecated("old", BETA, "old-b")
        .copy("Retired")
        .build()
}

/// A serving row its source does not list is not offered; a source whose
/// catalog can't be read leaves its apps out and says so.
#[tokio::test]
async fn browsing_checks_serving_rows_against_their_source() {
    let world = World::new();
    world.alpha.listing(&[]);
    *world.gamma.apps.lock().unwrap() = Err("down".to_owned());
    let connectors = world.connectors(catalog());

    let page = connectors.search(&user(), None, None, None).await.unwrap();
    // `old` is served nowhere and the user holds no connection to it.
    assert!(page.apps.is_empty(), "{:?}", page.apps);
    assert!(page.incomplete);
    assert!(!connectors.connectable(&app("one")).await.unwrap());
    assert!(connectors.inspect(&user(), &app("suite")).await.is_err());
}

/// Holders: only sources with a row of the app (and its parent's source
/// app) that registered the capability are asked.
#[tokio::test]
async fn holders_ask_only_sources_with_a_row_and_the_capability() {
    let world = world();
    world
        .gamma
        .holding(user(), connection("suite", app_key("suite"), &["suite"]));
    *world.gamma.holders.lock().unwrap() = vec![user()];
    let connectors = world.connectors(catalog());
    let actor = Actor::Sync {
        integration: app("files"),
    };

    let holders = connectors
        .holders(&app("files"), actor.clone())
        .await
        .unwrap();
    assert_eq!(world.gamma.calls(), vec!["holders suite,suite/files"]);
    assert_eq!(holders.len(), 1);
    assert_eq!(holders[0].app(), &app("suite"));
    assert_eq!(holders[0].actor(), &actor);

    // `one` has rows on alpha and beta, neither of which keeps holders.
    assert!(
        connectors
            .holders(&app("one"), Actor::User)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(world.gamma.calls().len(), 1);
}

/// Finishing a redirect: only the source that started the flow answers,
/// and only for an account the caller may finish for.
#[tokio::test]
async fn a_redirect_finishes_only_for_an_account_the_caller_may_finish_for() {
    let world = world();
    world
        .beta
        .holding(user(), connection("one", app_key("one"), &["one-b"]));
    world
        .beta
        .flows
        .lock()
        .unwrap()
        .push(("state-1".to_owned(), user(), app_key("one")));
    let connectors = world.connectors(catalog());
    let redirect = ConnectRedirect {
        state: "state-1".to_owned(),
        code: Some("code".to_owned()),
        iss: None,
        error: None,
    };

    assert!(matches!(
        connectors
            .finish_connect(Some(&[other_user()]), &redirect)
            .await,
        Err(ConnectorsError::UnknownConnect)
    ));
    assert!(world.beta.calls().is_empty());

    let finished = connectors
        .finish_connect(Some(&[other_user(), user()]), &redirect)
        .await
        .unwrap();
    assert_eq!(finished.user(), &user());
    assert_eq!(finished.connectors()[0].key(), &app_key("one"));

    let public = connectors.finish_connect(None, &redirect).await.unwrap();
    assert_eq!(public.user(), &user());
}

/// Adding a server goes to the directory and answers it as listed.
#[tokio::test]
async fn adding_a_server_goes_to_the_directory() {
    let world = world();
    let connectors = world.connectors(catalog());
    let url = "https://tools.example.com/mcp";

    let added = connectors
        .add_server(&user(), server(url), "Tools", AddedBy::User, None)
        .await
        .unwrap();
    assert_eq!(added.key(), &server_key(url));
    assert!(matches!(
        connectors
            .add_server(&user(), server(url), " ", AddedBy::User, None)
            .await,
        Err(ConnectorsError::EmptyName)
    ));
}

/// Adding a server with static API-key auth reports it as connected with
/// non-secret auth metadata, and rotating the key reaches the holder while
/// rejecting catalog apps.
#[tokio::test]
async fn adding_and_updating_static_auth_on_a_custom_server() {
    let world = world();
    let connectors = world.connectors(catalog());
    let url = "https://api-key.example.com/mcp";
    let auth = crate::models::StaticServerAuth::new("Bearer sk_initial", None).unwrap();

    let added = connectors
        .add_server(&user(), server(url), "Keyed", AddedBy::User, Some(auth))
        .await
        .unwrap();
    assert_eq!(added.key(), &server_key(url));
    assert_eq!(added.status(), Status::Connected);
    assert_eq!(
        added.auth(),
        Some(&crate::models::ServerAuth::ApiKey { header_name: None })
    );

    let rotated = crate::models::StaticServerAuth::new("sk_rotated", Some("X-API-Key")).unwrap();
    connectors
        .set_static_auth(&user(), &server_key(url), Some(rotated))
        .await
        .unwrap();
    assert!(
        world
            .servers
            .calls()
            .iter()
            .any(|call| call.contains("StaticAuth") && !call.contains("sk_rotated")),
        "update call must reach source without logging raw secret"
    );

    assert!(matches!(
        connectors
            .set_static_auth(&user(), &app_key("one"), None)
            .await,
        Err(ConnectorsError::InvalidServerAuth(
            crate::models::InvalidServerAuth::UnsupportedForApp
        ))
    ));
}

/// A server added at an address another source lists as one of its apps
/// (a built-in vendor server) answers as that app.
#[tokio::test]
async fn adding_a_server_at_a_built_in_address_answers_the_app() {
    let world = world();
    let url = "https://one.example.com/mcp";
    world
        .alpha
        .holding(user(), connection("one", server_key(url), &["one-a"]));
    let connectors = world.connectors(catalog());

    let added = connectors
        .add_server(&user(), server(url), "One", AddedBy::User, None)
        .await
        .unwrap();
    assert_eq!(added.key(), &app_key("one"));
}

/// Changes reach every source holding a connection to the key; removing
/// every connection of an account revokes each.
#[tokio::test]
async fn changes_reach_every_holder() {
    let world = world();
    world
        .alpha
        .holding(user(), connection("one-a", app_key("one"), &["one-a"]));
    world
        .beta
        .holding(user(), connection("one-b", app_key("one"), &["one-b"]));
    let connectors = world.connectors(catalog());

    connectors
        .set_enabled(&user(), &app_key("one"), false)
        .await
        .unwrap();
    assert_eq!(world.alpha.calls(), vec!["update one Enabled(false)"]);
    assert_eq!(world.beta.calls(), vec!["update one Enabled(false)"]);

    let revoked = connectors.remove(&user(), &app_key("one")).await.unwrap();
    assert_eq!(revoked, Some(VendorRevocation::Revoked));
    assert!(matches!(
        connectors.remove(&user(), &app_key("one")).await,
        Err(ConnectorsError::NotFound(_))
    ));
}

/// Beta retired: `one` serves on alpha, `suite` on gamma with its `files`
/// endpoint, `gone` nowhere; beta keeps a deprecated row of each.
fn retired_catalog() -> CatalogTable {
    CatalogFixture::default()
        .source(BETA, ServingStatus::Deprecated, None)
        .serving("one", ALPHA, "one-a")
        .deprecated("one", BETA, "one-b")
        .serving("suite", GAMMA, "suite")
        .serving("files", GAMMA, "suite/files")
        .part_of("suite")
        .deprecated("files", BETA, "files-b")
        .deprecated("gone", BETA, "gone-b")
        .named("gone", "Gone App", None)
        .build()
}

fn retired_world() -> World {
    let world = World::new();
    world.alpha.listing(&["one-a"]);
    world.beta.listing(&["one-b", "files-b", "gone-b"]);
    world.gamma.listing(&["suite", "suite/files"]);
    for (slug, source_app) in [("one", "one-b"), ("files", "files-b"), ("gone", "gone-b")] {
        world
            .beta
            .holding(user(), connection(slug, app_key(slug), &[source_app]));
    }
    world
}

/// A retired source's connections are never listed, counted, offered in
/// browsing or named as a provider.
#[tokio::test]
async fn a_retired_sources_connections_are_invisible() {
    let world = retired_world();
    let connectors = world.connectors(retired_catalog());

    assert!(connectors.list(&user()).await.unwrap().is_empty());
    let connections = connectors.connections(&user(), Actor::User).await.unwrap();
    assert_eq!(connections.status(&app_key("one")), Status::NotConnected);

    let page = connectors.search(&user(), None, None, None).await.unwrap();
    let ids: Vec<&str> = page.apps.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, vec!["one", "suite"]);
    assert!(
        connectors
            .inspect(&user(), &app("gone"))
            .await
            .unwrap()
            .is_none()
    );

    let providers = connectors
        .providers(&user(), &[app("one"), app("gone")])
        .await
        .unwrap();
    assert_eq!(providers.get(&app("one")).map(|p| p.name), Some("alpha"));
    assert!(!providers.contains_key(&app("gone")));
}

/// The apps held at a retired source are listed by the integration to
/// connect (an endpoint as its parent), connectable where something serves
/// them, by name.
#[tokio::test]
async fn previous_apps_are_listed_by_the_integration_to_connect() {
    let world = retired_world();
    let connectors = world.connectors(retired_catalog());

    let previous = connectors.previous(&user()).await.unwrap();
    let shown: Vec<(&str, &str, bool)> = previous
        .iter()
        .map(|app| (app.app.as_str(), app.name.as_str(), app.connectable))
        .collect();
    assert_eq!(
        shown,
        vec![
            ("gone", "Gone App", false),
            ("one", "one-a app", true),
            ("suite", "suite app", true),
        ]
    );
    assert_eq!(
        previous[0].icon_url.as_deref(),
        Some("https://icons.example.com/gone-b.png")
    );
    assert_eq!(
        previous[2].icon_url.as_deref(),
        Some("https://icons.example.com/suite.png")
    );
    assert!(world.beta.calls().is_empty());
    assert!(connectors.previous(&other_user()).await.unwrap().is_empty());
}

/// An app the user holds a working connection to again leaves the list,
/// and its old connections are deleted without revoking; one disabled or
/// needing reauth stays.
#[tokio::test]
async fn a_reconnected_previous_app_leaves_and_its_old_connection_goes() {
    let world = retired_world();
    world
        .alpha
        .holding(user(), connection("one", app_key("one"), &["one-a"]));
    world.gamma.holding(
        user(),
        SourceConnection {
            enabled: false,
            ..connection("suite", app_key("suite"), &["suite"])
        },
    );
    let connectors = world.connectors(retired_catalog());

    let previous = connectors.previous(&user()).await.unwrap();
    let ids: Vec<&str> = previous.iter().map(|app| app.app.as_str()).collect();
    assert_eq!(ids, vec!["gone", "suite"]);
    assert_eq!(world.beta.calls(), vec!["remove one BestEffort"]);
    assert!(world.alpha.calls().is_empty());

    // Listed connections are untouched.
    let listing = connectors.list(&user()).await.unwrap();
    let keys: Vec<&ConnectorKey> = listing.iter().map(Connector::key).collect();
    assert_eq!(keys, vec![&app_key("one"), &app_key("suite")]);
}

/// Forgetting deletes every connection at a retired source, and nothing
/// anywhere else.
#[tokio::test]
async fn forgetting_previous_apps_deletes_only_retired_connections() {
    let world = retired_world();
    world
        .alpha
        .holding(user(), connection("one", app_key("one"), &["one-a"]));
    let connectors = world.connectors(retired_catalog());

    connectors.forget_previous(&user()).await.unwrap();
    let mut removed = world.beta.calls();
    removed.sort();
    assert_eq!(
        removed,
        vec![
            "remove files BestEffort",
            "remove gone BestEffort",
            "remove one BestEffort"
        ]
    );
    assert!(world.alpha.calls().is_empty());
    assert!(connectors.previous(&user()).await.unwrap().is_empty());
    assert_eq!(connectors.list(&user()).await.unwrap().len(), 1);
}
