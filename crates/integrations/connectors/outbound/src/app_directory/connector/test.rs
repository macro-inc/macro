use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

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
    ConnectorAppDirectory::new(Arc::new(Listing(apps)), shipped(), Vec::new())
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

/// Nango serves Microsoft Teams and Slack; the connector lists Slack only.
/// Teams is listed from the shipped metadata, and Slack keeps the
/// connector's entry.
#[tokio::test]
async fn lists_the_apps_only_nango_serves() {
    let shipped = Arc::new(
        ShippedMetadata::parse(
            r#"{
                "microsoft_teams": {"name": "Microsoft Teams", "description": "Chat.", "icon_url": null, "categories": ["Communication"]},
                "github": {"name": "GitHub", "description": "Code hosting.", "icon_url": null, "categories": []}
            }"#,
        )
        .unwrap(),
    );
    let directory = ConnectorAppDirectory::new(
        Arc::new(Listing(vec![entry(
            "slack",
            "Slack",
            Some("https://connector.example/slack.svg"),
        )])),
        shipped,
        vec![app("microsoft_teams"), app("slack")],
    );

    let page = directory.search(&user(), None, None, 50).await.unwrap();

    assert_eq!(ids(&page), ["github", "microsoft_teams", "slack"]);
    assert_eq!(page.apps[1].name, "Microsoft Teams");
    assert_eq!(page.apps[1].categories, ["Communication"]);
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

/// Answers `on`, or fails.
struct Flag(Result<bool, ()>);

impl ConnectV2FlagReader for Flag {
    async fn read(&self, _user: &MacroUserIdStr<'static>) -> Result<bool, Report> {
        self.0.map_err(|()| rootcause::report!("flags down"))
    }
}

/// A directory that says which one answered.
struct Named(&'static str, AtomicBool);

#[async_trait::async_trait]
impl AppDirectory for Named {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        _search: Option<&str>,
        _cursor: Option<&str>,
        _limit: u32,
    ) -> Result<CatalogPage, Report> {
        self.1.store(true, Ordering::SeqCst);
        Ok(CatalogPage {
            apps: vec![CatalogApp {
                id: app(self.0),
                name: self.0.to_owned(),
                description: None,
                icon_url: None,
                categories: Vec::new(),
            }],
            next_cursor: None,
        })
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        Ok(None)
    }

    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }
}

async fn answered_by(flag: Result<bool, ()>, with_connector: bool) -> String {
    let off: Arc<dyn AppDirectory> = Arc::new(Named("today", AtomicBool::new(false)));
    let on: Arc<dyn AppDirectory> = Arc::new(Named("connector", AtomicBool::new(false)));
    let directory = FlaggedAppDirectory::new(Flag(flag), off, with_connector.then_some(on));
    let page = directory.search(&user(), None, None, 10).await.unwrap();
    page.apps[0].id.as_str().to_owned()
}

#[tokio::test]
async fn the_flag_picks_the_catalog() {
    assert_eq!(answered_by(Ok(false), true).await, "today");
    assert_eq!(answered_by(Ok(true), true).await, "connector");
    // A failed read is off.
    assert_eq!(answered_by(Err(()), true).await, "today");
    // Without the connector's client config nobody is on it.
    assert_eq!(answered_by(Ok(true), false).await, "today");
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
