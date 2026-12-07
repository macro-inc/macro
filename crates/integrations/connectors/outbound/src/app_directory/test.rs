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

struct FixedOverlays;

impl OverlayCatalog for FixedOverlays {
    async fn overlays(&self) -> Result<Overlays, Report> {
        Ok(Overlays::new([(
            ConnectorId::parse("linear").unwrap(),
            ServerUrl::parse("https://mcp.linear.app/mcp").unwrap(),
        )]))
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
        FixedOverlays,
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
