use super::*;
use crate::fake::FakeOverlays;
use crate::overlays::PgOverlayCatalog;
use connectors_core::catalog::Overlays;
use connectors_core::models::ServerUrl;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike as _;
use sqlx::PgPool;

const USER: &str = "macro|user@example.com";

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

fn directory(overlaid: &[&str]) -> NativeAppDirectory<FakeOverlays> {
    NativeAppDirectory::new(overlays(overlaid), shipped())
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
async fn the_catalog_is_the_overlaid_apps_and_github_by_name() {
    let directory = directory(&["sentry", "zeta_app"]);

    let page = directory.search(&user(USER), None, None, 20).await.unwrap();

    assert_eq!(ids(&page), vec!["github", "sentry", "zeta_app"]);
    assert_eq!(page.next_cursor, None);
    // GitHub and overlaid apps are all Macro's built-in directory: never
    // reported as a server the user added.
    let served: Vec<_> = page.apps.iter().map(|app| app.provider).collect();
    assert_eq!(
        served,
        [
            connectors_core::models::Provider::Macro,
            connectors_core::models::Provider::Macro,
            connectors_core::models::Provider::Macro,
        ]
    );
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
async fn every_native_app_is_one_the_hosted_directory_lists() {
    let directory = directory(&["sentry"]);

    let apps = directory.apps(&user(USER)).await.unwrap();

    assert!(apps.iter().all(|native| native.hosted_lists_it));
}

#[tokio::test]
async fn search_matches_name_or_slug_and_pages_by_offset() {
    let directory = directory(&["sentry", "zeta_app", "alpha", "beta"]);

    let by_name = directory
        .search(&user(USER), Some("zeta app"), None, 20)
        .await
        .unwrap();
    let by_slug = directory
        .search(&user(USER), Some("zeta_"), None, 20)
        .await
        .unwrap();
    let first = directory.search(&user(USER), None, None, 2).await.unwrap();
    let second = directory
        .search(&user(USER), None, first.next_cursor.as_deref(), 2)
        .await
        .unwrap();
    let last = directory
        .search(&user(USER), None, second.next_cursor.as_deref(), 2)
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
            .search(&user(USER), None, Some("not-a-number"), 2)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn an_app_no_native_source_serves_is_not_found_and_advertises_nothing() {
    let directory = directory(&["sentry"]);

    let missing = directory
        .retrieve(&user(USER), &app("gmail"))
        .await
        .unwrap();
    let tools = directory.tools(&user(USER), &app("sentry")).await.unwrap();

    assert_eq!(missing, None);
    assert!(tools.is_empty());
}
