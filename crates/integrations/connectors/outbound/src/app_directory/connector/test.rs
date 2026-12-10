use super::*;
use connectors_core::ports::RolloutFlags;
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
        products: Vec::new(),
        surfaces: Surfaces::new(true, false),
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
    // Each entry names who serves it, before the rules refine it: the
    // connector takes over an app it lists from Nango.
    let served: Vec<Provider> = page.apps.iter().map(|app| app.provider).collect();
    assert_eq!(served, [Provider::Macro, Provider::Nango, Provider::Macro]);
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

/// The connector's catalog can't be read: Macro's client login refused,
/// a 5xx, or no answer at all.
struct Unreadable(&'static str);

#[async_trait::async_trait]
impl ConnectorAppCatalog for Unreadable {
    async fn apps(&self) -> Result<Vec<ConnectorCatalogApp>, Report> {
        Err(rootcause::report!("{}", self.0))
    }
}

const CATALOG_FAILURES: [&str; 3] = [
    "the connector refused, status: 401, error: InvalidClient, error_description: \"kid not in the client's JWKS\"",
    "the connector answered 503",
    "error sending request: connection refused",
];

#[tokio::test]
async fn an_unreadable_connector_catalog_still_lists_macros_own_apps() {
    for failure in CATALOG_FAILURES {
        let directory =
            ConnectorAppDirectory::new(Arc::new(Unreadable(failure)), shipped(), Vec::new());

        let page = directory.search(&user(), None, None, 50).await.unwrap();

        assert_eq!(ids(&page), ["github"], "{failure}");
        assert_eq!(page.apps[0].provider, Provider::Macro, "{failure}");
        assert!(page.incomplete, "{failure}");
        assert_eq!(page.next_cursor, None);
    }
}

#[tokio::test]
async fn a_readable_connector_catalog_is_complete() {
    let directory = connector_directory(vec![entry("linear", "Linear", None)]);

    let page = directory.search(&user(), None, None, 50).await.unwrap();

    assert!(!page.incomplete);
}

#[tokio::test]
async fn looking_up_an_app_without_the_connectors_catalog() {
    let directory = ConnectorAppDirectory::new(
        Arc::new(Unreadable(CATALOG_FAILURES[0])),
        shipped(),
        Vec::new(),
    );

    let github = directory
        .retrieve(&user(), &ConnectorId::github())
        .await
        .unwrap();
    assert_eq!(github.map(|github| github.name).as_deref(), Some("GitHub"));
    // Whether the connector serves Linear is unknown, not a miss.
    assert!(directory.retrieve(&user(), &app("linear")).await.is_err());
}

/// Answers `on`, or fails.
struct Flag(Result<RolloutFlags, ()>);

impl RolloutFlagReader for Flag {
    async fn read(&self, _user: &MacroUserIdStr<'static>) -> Result<RolloutFlags, Report> {
        self.0.map_err(|()| rootcause::report!("flags down"))
    }
}

const OFF: RolloutFlags = RolloutFlags {
    connect_v2: false,
    nango: false,
    composio: false,
};
const CONNECT_V2: RolloutFlags = RolloutFlags {
    connect_v2: true,
    nango: false,
    composio: false,
};
const BOTH: RolloutFlags = RolloutFlags {
    connect_v2: true,
    nango: true,
    composio: false,
};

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
                products: Vec::new(),
                surfaces: None,
                availability: connectors_core::discovery::Availability::Available,
                provider: connectors_core::models::Provider::Pipedream,
            }],
            next_cursor: None,
            incomplete: false,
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

    async fn unavailable(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<BTreeSet<ConnectorId>, Report> {
        Ok(BTreeSet::from([app(self.0)]))
    }
}

fn on_directories() -> OnDirectories {
    OnDirectories {
        connector: Arc::new(Named("connector", AtomicBool::new(false))),
        nango: Arc::new(Named("nango", AtomicBool::new(false))),
        composio: Arc::new(Named("composio", AtomicBool::new(false))),
        nango_and_composio: Arc::new(Named("nango_and_composio", AtomicBool::new(false))),
    }
}

async fn answered_by(flag: Result<RolloutFlags, ()>, with_connector: bool) -> String {
    let off: Arc<dyn AppDirectory> = Arc::new(Named("today", AtomicBool::new(false)));
    let directory = FlaggedAppDirectory::new(Flag(flag), off, with_connector.then(on_directories));
    let page = directory.search(&user(), None, None, 10).await.unwrap();
    page.apps[0].id.as_str().to_owned()
}

#[tokio::test]
async fn the_flag_picks_the_catalog() {
    assert_eq!(answered_by(Ok(OFF), true).await, "today");
    assert_eq!(answered_by(Ok(CONNECT_V2), true).await, "connector");
    assert_eq!(answered_by(Ok(BOTH), true).await, "nango");
    let composio = RolloutFlags {
        connect_v2: true,
        nango: false,
        composio: true,
    };
    assert_eq!(answered_by(Ok(composio), true).await, "composio");
    let all = RolloutFlags {
        connect_v2: true,
        nango: true,
        composio: true,
    };
    assert_eq!(answered_by(Ok(all), true).await, "nango_and_composio");
    // `composio` without `connect-v2` is off.
    let composio_only = RolloutFlags {
        connect_v2: false,
        nango: false,
        composio: true,
    };
    assert_eq!(answered_by(Ok(composio_only), true).await, "today");
    // `nango` without `connect-v2` is off.
    let nango_only = RolloutFlags {
        connect_v2: false,
        nango: true,
        composio: false,
    };
    assert_eq!(answered_by(Ok(nango_only), true).await, "today");
    // A failed read is off.
    assert_eq!(answered_by(Err(()), true).await, "today");
    // Without the connector's client config nobody is on it.
    assert_eq!(answered_by(Ok(BOTH), false).await, "today");
}

/// The unavailable apps come from the directory the flag picks, so the
/// Pipedream outage's greyed-out apps reach a user off the flag.
#[tokio::test]
async fn the_flag_picks_the_unavailable_apps() {
    let off: Arc<dyn AppDirectory> = Arc::new(Named("today", AtomicBool::new(false)));
    let flagged =
        |flag| FlaggedAppDirectory::new(Flag(flag), Arc::clone(&off), Some(on_directories()));

    let off_flag = flagged(Ok(OFF)).unavailable(&user()).await.unwrap();
    let on_flag = flagged(Ok(CONNECT_V2)).unavailable(&user()).await.unwrap();

    assert_eq!(off_flag, BTreeSet::from([app("today")]));
    assert_eq!(on_flag, BTreeSet::from([app("connector")]));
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

/// A provider's entry says what it offers; GitHub, Macro's own, says nothing
/// and keeps its usual badge.
#[tokio::test]
async fn entries_carry_the_providers_surfaces_and_github_none() {
    let api_only = ConnectorCatalogApp {
        surfaces: Surfaces::new(false, true),
        ..entry("notion-api", "Notion API", None)
    };
    let directory = connector_directory(vec![entry("notion-mcp", "Notion", None), api_only]);

    let page = directory.search(&user(), None, None, 50).await.unwrap();
    let surfaces = |slug: &str| {
        page.apps
            .iter()
            .find(|listed| listed.id.as_str() == slug)
            .unwrap()
            .surfaces
            .map(|surfaces| (surfaces.mcp(), surfaces.api()))
    };

    assert_eq!(surfaces("notion-mcp"), Some((true, false)));
    assert_eq!(surfaces("notion-api"), Some((false, true)));
    assert_eq!(surfaces("github"), None);
}

/// A hosted source serving `apps`, each with its logo.
struct LogoSource(Vec<(&'static str, Option<&'static str>)>);

#[async_trait::async_trait]
impl AppsAbove for LogoSource {
    async fn apps(&self) -> std::collections::HashSet<ConnectorId> {
        self.0.iter().map(|(slug, _)| app(slug)).collect()
    }

    async fn apps_with_logos(&self) -> HashMap<ConnectorId, Option<String>> {
        self.0
            .iter()
            .map(|(slug, logo)| (app(slug), logo.map(str::to_owned)))
            .collect()
    }
}

#[tokio::test]
async fn a_hosted_app_without_a_shipped_icon_shows_the_sources_logo() {
    let directory = connector_directory(Vec::new()).with_hosted(
        Provider::Composio,
        Arc::new(LogoSource(vec![
            ("slackbot", Some("https://logos.example/slackbot")),
            ("sentry", Some("https://logos.example/sentry")),
        ])),
    );

    let page = directory.search(&user(), None, None, 50).await.unwrap();
    let icon = |slug: &str| {
        page.apps
            .iter()
            .find(|listed| listed.id.as_str() == slug)
            .and_then(|listed| listed.icon_url.clone())
    };

    assert_eq!(
        icon("slackbot").as_deref(),
        Some("https://logos.example/slackbot")
    );
    // Macro's shipped icon wins where there is one.
    assert_eq!(
        icon("sentry").as_deref(),
        Some("https://sentry.example/icon.png")
    );
}

#[tokio::test]
async fn a_providers_products_are_listed_and_searchable() {
    let google = ConnectorCatalogApp {
        products: vec!["Drive".to_owned(), "Docs".to_owned(), "Sheets".to_owned()],
        ..entry("google", "Google", None)
    };
    let directory = connector_directory(vec![google, entry("notion", "Notion", None)]);

    let page = directory.search(&user(), None, None, 50).await.unwrap();
    let listed = page
        .apps
        .iter()
        .find(|listed| listed.id.as_str() == "google")
        .unwrap();
    assert_eq!(listed.products, ["Drive", "Docs", "Sheets"]);

    for query in ["drive", "google drive", "gdrive", "docs", "sheets"] {
        let page = directory
            .search(&user(), Some(query), None, 50)
            .await
            .unwrap();
        assert_eq!(ids(&page), ["google"], "searching {query:?}");
    }
}
