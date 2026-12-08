use super::*;
use crate::fake::FakeMacroConnectEnabledFlag;

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(&format!("{id}@example.com")).unwrap()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

struct FakeConnect {
    down: bool,
}

#[async_trait::async_trait]
impl ConnectCatalog for FakeConnect {
    async fn apps(&self) -> Result<Vec<ConnectCatalogApp>, Report> {
        if self.down {
            return Err(rootcause::report!("Connect is down"));
        }
        Ok([
            ("notion", "Notion"),
            ("sentry", "Sentry"),
            ("github", "Connector GitHub"),
        ]
        .into_iter()
        .map(|(slug, name)| ConnectCatalogApp {
            ids: vec![app(slug)],
            name: name.to_owned(),
            description: Some("Connector catalog entry.".to_owned()),
            icon_url: Some(format!("https://connect.example/{slug}.svg")),
        })
        .collect())
    }
}

fn directory(connect: Option<FakeConnect>) -> NativeAppDirectory<FakeMacroConnectEnabledFlag> {
    NativeAppDirectory::new(
        FakeMacroConnectEnabledFlag(
            [
                (user("on"), Ok(true)),
                (user("off"), Ok(false)),
                (user("broken"), Err("flag provider down".to_owned())),
            ]
            .into_iter()
            .collect(),
        ),
        connect.map(|connect| Arc::new(connect) as Arc<dyn ConnectCatalog>),
    )
}

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

#[tokio::test]
async fn without_connect_the_catalog_is_only_github() {
    let directory = directory(None);
    let page = directory.search(&user("on"), None, None, 20).await.unwrap();
    assert_eq!(ids(&page), ["github"]);
    assert_eq!(page.next_cursor, None);
    assert!(
        directory
            .retrieve(&user("on"), &app("sentry"))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn connect_apps_require_both_the_rollout_and_a_catalog_entry() {
    let directory = directory(Some(FakeConnect { down: false }));
    let on = directory.search(&user("on"), None, None, 20).await.unwrap();
    assert_eq!(ids(&on), ["github", "notion", "sentry"]);
    for id in ["off", "broken"] {
        let page = directory.search(&user(id), None, None, 20).await.unwrap();
        assert_eq!(ids(&page), ["github"]);
        assert!(
            directory
                .retrieve(&user(id), &app("notion"))
                .await
                .unwrap()
                .is_none()
        );
    }
    assert!(
        directory
            .retrieve(&user("on"), &app("figma"))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn connector_metadata_is_used_except_for_the_account_link() {
    let directory = directory(Some(FakeConnect { down: false }));
    let notion = directory
        .retrieve(&user("on"), &app("notion"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        notion.icon_url.as_deref(),
        Some("https://connect.example/notion.svg")
    );
    assert!(notion.categories.is_empty());
    let github = directory
        .retrieve(&user("on"), &app("github"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(github.name, "GitHub");
}

#[tokio::test]
async fn connect_being_down_leaves_only_the_account_link() {
    let directory = directory(Some(FakeConnect { down: true }));
    let page = directory.search(&user("on"), None, None, 20).await.unwrap();
    assert_eq!(ids(&page), ["github"]);
}

#[tokio::test]
async fn search_matches_name_or_slug_and_pages_by_offset() {
    let directory = directory(Some(FakeConnect { down: false }));
    let matching = directory
        .search(&user("on"), Some("SENTRY"), None, 20)
        .await
        .unwrap();
    let first = directory.search(&user("on"), None, None, 2).await.unwrap();
    let last = directory
        .search(&user("on"), None, first.next_cursor.as_deref(), 2)
        .await
        .unwrap();
    assert_eq!(ids(&matching), ["sentry"]);
    assert_eq!(ids(&first), ["github", "notion"]);
    assert_eq!(ids(&last), ["sentry"]);
    assert_eq!(last.next_cursor, None);
    assert!(
        directory
            .search(&user("on"), None, Some("not-a-number"), 2)
            .await
            .is_err()
    );
    assert!(
        directory
            .tools(&user("on"), &app("sentry"))
            .await
            .unwrap()
            .is_empty()
    );
}
