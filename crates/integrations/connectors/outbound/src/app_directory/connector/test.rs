use super::*;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn shipped() -> Arc<ShippedMetadata> {
    Arc::new(
        ShippedMetadata::parse(
            r#"{
                "sentry": {"name": "Sentry", "description": "Error monitoring.", "icon_url": "https://sentry.example/icon.png", "categories": ["Developer Tools"]},
                "github": {"name": "GitHub", "description": "Code hosting.", "icon_url": null, "categories": ["Developer Tools"]}
            }"#,
        )
        .unwrap(),
    )
}

/// The connector lists `apps`.
struct Listing(Vec<ConnectorCatalogApp>);

#[async_trait::async_trait]
impl ConnectorAppCatalog for Listing {
    async fn apps(&self) -> Result<Vec<ConnectorCatalogApp>, Report> {
        Ok(self.0.clone())
    }
}

fn entry(slug: &str, name: &str, icon: Option<&str>) -> ConnectorCatalogApp {
    ConnectorCatalogApp {
        ids: vec![app(slug)],
        name: name.to_owned(),
        description: None,
        icon_url: icon.map(str::to_owned),
    }
}

fn connector_directory(apps: Vec<ConnectorCatalogApp>) -> ConnectorAppDirectory {
    ConnectorAppDirectory::new(Some(Arc::new(Listing(apps))), shipped())
}

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

#[tokio::test]
async fn lists_github_and_the_connectors_apps_only() {
    let directory = connector_directory(vec![
        entry(
            "slack",
            "Slack",
            Some("https://connector.example/slack.svg"),
        ),
        entry("linear", "Linear", None),
    ]);

    let page = directory.search(&user(), None, None, 50).await.unwrap();

    assert_eq!(ids(&page), ["github", "linear", "slack"]);
    assert_eq!(
        page.apps[2].icon_url.as_deref(),
        Some("https://connector.example/slack.svg")
    );
}

#[tokio::test]
async fn github_is_never_the_connectors() {
    let directory = connector_directory(vec![entry("github", "GitHub (connector)", None)]);

    let github = directory
        .retrieve(&user(), &ConnectorId::github())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(github.name, "GitHub");
}

/// The connector lists Sentry with no icon or description.
#[tokio::test]
async fn a_connector_entry_without_an_icon_keeps_the_shipped_icon_and_description() {
    let directory = connector_directory(vec![entry("sentry", "Sentry (connector)", None)]);

    let sentry = directory
        .retrieve(&user(), &app("sentry"))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(sentry.name, "Sentry (connector)");
    assert_eq!(
        sentry.icon_url.as_deref(),
        Some("https://sentry.example/icon.png")
    );
    assert_eq!(sentry.description.as_deref(), Some("Error monitoring."));
    assert_eq!(sentry.categories, ["Developer Tools"]);
}

/// A process that is not the connector's client lists GitHub alone.
#[tokio::test]
async fn without_the_connector_the_catalog_is_github_alone() {
    let directory = ConnectorAppDirectory::new(None, shipped());

    let page = directory.search(&user(), None, None, 50).await.unwrap();
    let tools = directory
        .tools(&user(), &ConnectorId::github())
        .await
        .unwrap();

    assert_eq!(ids(&page), ["github"]);
    assert!(tools.is_empty());
}

/// A provider takes Macro's shipped icon and categories only where an entry
/// clearly is it; otherwise its own name and icon stand alone.
#[tokio::test]
async fn shipped_metadata_applies_only_where_it_clearly_matches() {
    let directory = connector_directory(vec![
        entry("sentry-mcp", "Sentry", None),
        entry(
            "acme-suite",
            "Acme Suite",
            Some("https://connector.example/acme.svg"),
        ),
    ]);

    let sentry = directory
        .retrieve(&user(), &app("sentry-mcp"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        sentry.icon_url.as_deref(),
        Some("https://sentry.example/icon.png")
    );
    assert_eq!(sentry.categories, ["Developer Tools"]);

    let acme = directory
        .retrieve(&user(), &app("acme-suite"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(acme.name, "Acme Suite");
    assert_eq!(
        acme.icon_url.as_deref(),
        Some("https://connector.example/acme.svg")
    );
    assert!(acme.categories.is_empty());
}
