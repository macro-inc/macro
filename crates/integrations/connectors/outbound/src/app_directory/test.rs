use super::*;
use async_trait::async_trait;
use connector_core::model::{
    ConnectOptions, ConnectSession, ConnectTarget, Error as ServiceError, MacroUserId, ProviderId,
    ProviderKind, Result as ServiceResult, SessionId, SessionOutcome,
};
use connector_core::ports::inbound::Connect;
use connectors_core::catalog::Overlays;
use connectors_core::models::ServerUrl;
use macro_user_id::cowlike::CowLike;

struct Catalog(Vec<Provider>);

#[async_trait]
impl Connect for Catalog {
    async fn providers(&self) -> ServiceResult<Vec<Provider>> {
        Ok(self.0.clone())
    }

    async fn begin(
        &self,
        _user: &MacroUserId,
        _target: ConnectTarget,
        _opts: ConnectOptions,
    ) -> ServiceResult<ConnectSession> {
        Err(ServiceError::Unavailable)
    }

    async fn session(&self, _user: &MacroUserId, _id: &SessionId) -> ServiceResult<SessionOutcome> {
        Err(ServiceError::Unavailable)
    }
}

struct Flag(bool);

impl ConnectorServiceFlagReader for Flag {
    async fn read(&self, _user: &MacroUserIdStr<'static>) -> Result<bool, Report> {
        Ok(self.0)
    }
}

/// The overlay table: `(slug, server)` rows.
struct FixedOverlays(Vec<(&'static str, &'static str)>);

impl FixedOverlays {
    fn linear() -> Self {
        Self(vec![("linear", "https://mcp.linear.app/mcp")])
    }
}

impl OverlayCatalog for FixedOverlays {
    async fn overlays(&self) -> Result<Overlays, Report> {
        Ok(Overlays::new(self.0.iter().map(|(slug, server)| {
            (
                ConnectorId::parse(slug).unwrap(),
                ServerUrl::parse(server).unwrap(),
            )
        })))
    }
}

/// A service whose catalog can't be read.
struct Down;

#[async_trait]
impl Connect for Down {
    async fn providers(&self) -> ServiceResult<Vec<Provider>> {
        Err(ServiceError::Unavailable)
    }

    async fn begin(
        &self,
        _user: &MacroUserId,
        _target: ConnectTarget,
        _opts: ConnectOptions,
    ) -> ServiceResult<ConnectSession> {
        Err(ServiceError::Unavailable)
    }

    async fn session(&self, _user: &MacroUserId, _id: &SessionId) -> ServiceResult<SessionOutcome> {
        Err(ServiceError::Unavailable)
    }
}

fn provider(id: &str, name: &str, kind: ProviderKind) -> Provider {
    Provider {
        id: ProviderId(id.to_owned()),
        name: name.to_owned(),
        kind,
        icon_url: None,
        scopes: Vec::new(),
    }
}

fn directory(on: bool) -> ServiceAppDirectory<Flag, FixedOverlays> {
    directory_with(on, FixedOverlays::linear())
}

fn directory_with(on: bool, overlays: FixedOverlays) -> ServiceAppDirectory<Flag, FixedOverlays> {
    let providers = vec![
        provider("notion", "Notion API", ProviderKind::Api),
        provider("notion-mcp", "Notion", ProviderKind::Mcp),
        provider("linear", "Linear", ProviderKind::Api),
        provider("github-mcp", "GitHub", ProviderKind::Mcp),
        provider("google-mail-mcp", "Gmail", ProviderKind::Mcp),
    ];
    ServiceAppDirectory::new(
        Arc::new(ProviderCatalog::new(Arc::new(Catalog(providers)))),
        Flag(on),
        overlays,
    )
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned()
}

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

/// One entry per app, named by the provider it connects through, by name.
#[tokio::test]
async fn one_entry_per_app_by_name() {
    let page = directory(true)
        .search(&user(), None, None, 20)
        .await
        .unwrap();
    assert_eq!(ids(&page), ["github", "gmail", "linear", "notion"]);
    assert_eq!(page.apps[3].name, "Notion");
    assert_eq!(page.next_cursor, None);
}

/// Without the rollout only what connects without the service is offered.
#[tokio::test]
async fn flag_off_offers_only_apps_connectable_without_the_service() {
    let directory = directory(false);
    let page = directory.search(&user(), None, None, 20).await.unwrap();
    assert_eq!(ids(&page), ["github", "linear"]);
    let notion = ConnectorId::parse("notion").unwrap();
    assert_eq!(directory.retrieve(&user(), &notion).await.unwrap(), None);
}

/// Search matches names and slugs; pages follow the cursor.
#[tokio::test]
async fn search_and_pages() {
    let directory = directory(true);
    let page = directory
        .search(&user(), Some("gma"), None, 20)
        .await
        .unwrap();
    assert_eq!(ids(&page), ["gmail"]);

    let first = directory.search(&user(), None, None, 3).await.unwrap();
    assert_eq!(ids(&first), ["github", "gmail", "linear"]);
    let rest = directory
        .search(&user(), None, first.next_cursor.as_deref(), 3)
        .await
        .unwrap();
    assert_eq!(ids(&rest), ["notion"]);
    assert_eq!(rest.next_cursor, None);
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

/// Overlaid apps the service doesn't list are offered all the same, with
/// or without the rollout: named from their slug (or the curated map) and
/// pictured by their server's site favicon.
#[tokio::test]
async fn overlaid_apps_the_service_does_not_list_are_always_offered() {
    let overlays = || {
        FixedOverlays(vec![
            ("linear", "https://mcp.linear.app/mcp"),
            ("bright_data", "https://mcp.brightdata.com/mcp"),
            ("posthog", "https://mcp.posthog.com/mcp"),
        ])
    };
    for on in [true, false] {
        let directory = directory_with(on, overlays());
        let page = directory.search(&user(), None, None, 20).await.unwrap();
        let expected: &[&str] = if on {
            &[
                "bright_data",
                "github",
                "gmail",
                "linear",
                "notion",
                "posthog",
            ]
        } else {
            &["bright_data", "github", "linear", "posthog"]
        };
        assert_eq!(ids(&page), expected, "flag {on}");

        let bright = directory
            .retrieve(&user(), &app("bright_data"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(bright.name, "Bright Data");
        assert_eq!(
            bright.icon_url.as_deref(),
            Some("https://brightdata.com/favicon.ico")
        );
        let posthog = directory
            .retrieve(&user(), &app("posthog"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(posthog.name, "PostHog");
    }
}

/// Where the service lists an overlaid app, its entry wins: its name, and
/// the overlay's icon only where the service has none.
#[tokio::test]
async fn the_services_entry_wins_for_an_app_it_lists() {
    let directory = ServiceAppDirectory::new(
        Arc::new(ProviderCatalog::new(Arc::new(Catalog(vec![provider(
            "linear",
            "Linear (hosted)",
            ProviderKind::Api,
        )])))),
        Flag(true),
        FixedOverlays::linear(),
    );

    let linear = directory
        .retrieve(&user(), &app("linear"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(linear.name, "Linear (hosted)");
    assert_eq!(
        linear.icon_url.as_deref(),
        Some("https://linear.app/favicon.ico")
    );
}

/// Without the connector service, or with its catalog down, the overlaid
/// apps and GitHub are still offered.
#[tokio::test]
async fn overlays_and_github_are_offered_without_the_service() {
    let without = ServiceAppDirectory::without_service(Flag(true), FixedOverlays::linear());
    let down = ServiceAppDirectory::new(
        Arc::new(ProviderCatalog::new(Arc::new(Down))),
        Flag(true),
        FixedOverlays::linear(),
    );

    for directory in [without, down] {
        let page = directory.search(&user(), None, None, 20).await.unwrap();
        assert_eq!(ids(&page), ["github", "linear"]);
        assert_eq!(page.apps[0].name, "GitHub");
    }
}

/// Slugs overlaid at one server are browsed as one app (the one the service
/// lists, else the first slug), and each can still be retrieved.
#[tokio::test]
async fn slugs_sharing_a_server_are_browsed_once() {
    let overlays = || {
        FixedOverlays(vec![
            ("apify", "https://mcp.apify.com"),
            ("apify_oauth", "https://mcp.apify.com"),
            ("airtable", "https://mcp.airtable.com/mcp"),
            ("airtable_oauth", "https://mcp.airtable.com/mcp"),
        ])
    };
    let directory = ServiceAppDirectory::new(
        Arc::new(ProviderCatalog::new(Arc::new(Catalog(vec![provider(
            "airtable-mcp",
            "Airtable",
            ProviderKind::Mcp,
        )])))),
        Flag(false),
        overlays(),
    );

    let page = directory.search(&user(), None, None, 20).await.unwrap();
    assert_eq!(ids(&page), ["airtable_oauth", "apify", "github"]);
    for hidden in ["apify_oauth", "airtable"] {
        assert!(
            directory
                .retrieve(&user(), &app(hidden))
                .await
                .unwrap()
                .is_some(),
            "{hidden}"
        );
    }
}
