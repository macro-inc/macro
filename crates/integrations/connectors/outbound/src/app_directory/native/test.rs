use super::*;
use crate::fake::{FakeMacroConnectEnabledFlag, FakeOverlays};
use crate::overlays::PgOverlayCatalog;
use connectors_core::catalog::Overlays;
use connectors_core::models::ServerUrl;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike as _;
use sqlx::PgPool;

const ON: &str = "macro|on@example.com";
const OFF: &str = "macro|off@example.com";
const BROKEN: &str = "macro|broken@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn overlays(slugs: &[&str]) -> FakeOverlays {
    FakeOverlays(Overlays::new(slugs.iter().map(|slug| {
        (
            app(slug),
            ServerUrl::parse(&format!("https://mcp.{slug}.example/mcp")).unwrap(),
        )
    })))
}

fn flags() -> FakeMacroConnectEnabledFlag {
    FakeMacroConnectEnabledFlag(
        [
            (user(ON), Ok(true)),
            (user(OFF), Ok(false)),
            (user(BROKEN), Err("flag provider down".to_owned())),
        ]
        .into_iter()
        .collect(),
    )
}

fn shipped() -> Arc<ShippedMetadata> {
    Arc::new(
        ShippedMetadata::parse(
            r#"{
                "sentry": {"name": "Sentry", "description": "Error monitoring.", "icon_url": "https://sentry.example/icon.png", "categories": ["Developer Tools"]},
                "github": {"name": "GitHub", "description": "Code hosting.", "icon_url": null, "categories": ["Developer Tools"]},
                "notion": {"name": "Notion", "description": "Docs.", "icon_url": null, "categories": ["Productivity"]}
            }"#,
        )
        .unwrap(),
    )
}

/// Connect's catalog: Notion (replacing the hosted `notion`) and an app only
/// Connect serves.
struct FakeConnect {
    down: bool,
}

#[async_trait::async_trait]
impl ConnectCatalog for FakeConnect {
    async fn apps(&self) -> Result<Vec<ConnectCatalogApp>, Report> {
        if self.down {
            return Err(rootcause::report!("Connect is down"));
        }
        Ok(vec![
            ConnectCatalogApp {
                ids: vec![app("notion")],
                name: "Notion (Connect)".to_owned(),
                description: Some("Notion through Connect.".to_owned()),
                icon_url: Some("https://connect.example/notion.svg".to_owned()),
            },
            ConnectCatalogApp {
                ids: vec![app("acme")],
                name: "Acme".to_owned(),
                description: None,
                icon_url: None,
            },
        ])
    }
}

fn directory(
    overlaid: &[&str],
    connect: Option<FakeConnect>,
) -> NativeAppDirectory<FakeOverlays, FakeMacroConnectEnabledFlag> {
    NativeAppDirectory::new(
        overlays(overlaid),
        flags(),
        connect.map(|connect| Arc::new(connect) as Arc<dyn ConnectCatalog>),
        shipped(),
    )
}

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

#[test]
fn the_shipped_metadata_parses() {
    let shipped = ShippedMetadata::load().unwrap();

    let github = shipped.get(&ConnectorId::github()).unwrap();
    assert_eq!(github.name, "GitHub");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_overlaid_app_ships_its_metadata(pool: PgPool) {
    let overlays = PgOverlayCatalog::new(pool).overlays().await.unwrap();
    let shipped = ShippedMetadata::load().unwrap();

    let mut missing: Vec<_> = overlays
        .apps()
        .filter(|app| shipped.get(app).is_none())
        .map(ConnectorId::as_str)
        .collect();
    missing.sort_unstable();
    assert!(
        missing.is_empty(),
        "add these overlaid apps to native_apps.json: {missing:?}"
    );
    assert!(overlays.apps().count() > 400);
}

#[test]
fn a_slug_with_no_metadata_is_named_from_the_slug() {
    assert_eq!(name_from_slug("google_drive"), "Google Drive");
    assert_eq!(name_from_slug("ai-ml_api"), "Ai Ml Api");
}

#[tokio::test]
async fn without_connect_the_catalog_is_the_overlaid_apps_and_github_by_name() {
    let directory = directory(&["sentry", "zeta_app"], None);

    let page = directory.search(&user(ON), None, None, 20).await.unwrap();

    assert_eq!(ids(&page), vec!["github", "sentry", "zeta_app"]);
    assert_eq!(page.next_cursor, None);
    let sentry = &page.apps[1];
    assert_eq!(sentry.description.as_deref(), Some("Error monitoring."));
    assert_eq!(
        sentry.icon_url.as_deref(),
        Some("https://sentry.example/icon.png")
    );
    assert_eq!(sentry.categories, vec!["Developer Tools".to_owned()]);
    // An overlaid app shipped without metadata is still listed.
    assert_eq!(page.apps[2].name, "Zeta App");
}

#[tokio::test]
async fn connect_apps_are_listed_only_for_a_user_on_the_rollout() {
    let directory = directory(&["sentry"], Some(FakeConnect { down: false }));

    let on = directory.search(&user(ON), None, None, 20).await.unwrap();
    let off = directory.search(&user(OFF), None, None, 20).await.unwrap();
    let broken = directory
        .search(&user(BROKEN), None, None, 20)
        .await
        .unwrap();

    assert_eq!(ids(&on), vec!["acme", "github", "notion", "sentry"]);
    assert_eq!(ids(&off), vec!["github", "sentry"]);
    // A failed flag read is off (rule 9).
    assert_eq!(ids(&broken), vec!["github", "sentry"]);
}

#[tokio::test]
async fn connects_entry_wins_but_keeps_the_shipped_categories() {
    let directory = directory(&["notion"], Some(FakeConnect { down: false }));

    let notion = directory
        .retrieve(&user(ON), &app("notion"))
        .await
        .unwrap()
        .unwrap();
    let off = directory
        .retrieve(&user(OFF), &app("notion"))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(notion.name, "Notion (Connect)");
    assert_eq!(
        notion.icon_url.as_deref(),
        Some("https://connect.example/notion.svg")
    );
    assert_eq!(notion.categories, vec!["Productivity".to_owned()]);
    assert_eq!(off.name, "Notion");
}

#[tokio::test]
async fn connect_being_down_leaves_the_rest_of_the_catalog() {
    let directory = directory(&["sentry"], Some(FakeConnect { down: true }));

    let page = directory.search(&user(ON), None, None, 20).await.unwrap();

    assert_eq!(ids(&page), vec!["github", "sentry"]);
}

#[tokio::test]
async fn search_matches_name_or_slug_and_pages_by_offset() {
    let directory = directory(&["sentry", "zeta_app", "alpha", "beta"], None);

    let by_name = directory
        .search(&user(OFF), Some("zeta app"), None, 20)
        .await
        .unwrap();
    let by_slug = directory
        .search(&user(OFF), Some("zeta_"), None, 20)
        .await
        .unwrap();
    let first = directory.search(&user(OFF), None, None, 2).await.unwrap();
    let second = directory
        .search(&user(OFF), None, first.next_cursor.as_deref(), 2)
        .await
        .unwrap();
    let last = directory
        .search(&user(OFF), None, second.next_cursor.as_deref(), 2)
        .await
        .unwrap();

    assert_eq!(ids(&by_name), vec!["zeta_app"]);
    assert_eq!(ids(&by_slug), vec!["zeta_app"]);
    assert_eq!(ids(&first), vec!["alpha", "beta"]);
    assert_eq!(ids(&second), vec!["github", "sentry"]);
    assert_eq!(ids(&last), vec!["zeta_app"]);
    assert_eq!(last.next_cursor, None);
    assert!(
        directory
            .search(&user(OFF), None, Some("not-a-number"), 2)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn an_app_no_native_source_serves_is_not_found_and_advertises_nothing() {
    let directory = directory(&["sentry"], None);

    let missing = directory.retrieve(&user(ON), &app("gmail")).await.unwrap();
    let tools = directory.tools(&user(ON), &app("sentry")).await.unwrap();

    assert_eq!(missing, None);
    assert!(tools.is_empty());
}

/// Connect lists Sentry with no icon or description.
struct BareConnect;

#[async_trait::async_trait]
impl ConnectCatalog for BareConnect {
    async fn apps(&self) -> Result<Vec<ConnectCatalogApp>, Report> {
        Ok(vec![ConnectCatalogApp {
            ids: vec![app("sentry")],
            name: "Sentry (Connect)".to_owned(),
            description: None,
            icon_url: None,
        }])
    }
}

#[tokio::test]
async fn a_connect_entry_without_an_icon_keeps_the_shipped_icon_and_description() {
    let directory = NativeAppDirectory::new(
        overlays(&["sentry"]),
        flags(),
        Some(Arc::new(BareConnect) as Arc<dyn ConnectCatalog>),
        shipped(),
    );

    let sentry = directory
        .retrieve(&user(ON), &app("sentry"))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(sentry.name, "Sentry (Connect)");
    assert_eq!(
        sentry.icon_url.as_deref(),
        Some("https://sentry.example/icon.png")
    );
    assert_eq!(sentry.description.as_deref(), Some("Error monitoring."));
}
