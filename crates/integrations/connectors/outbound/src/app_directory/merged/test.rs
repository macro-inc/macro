use super::*;
use crate::app_directory::native::ShippedMetadata;
use crate::app_directory::offline::OfflineAppDirectory;
use crate::fake::FakeOverlays;
use connectors_core::catalog::Overlays;
use connectors_core::discovery::Availability;
use connectors_core::models::ServerUrl;
use macro_user_id::cowlike::CowLike as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const USER: &str = "macro|user@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn hosted_app(slug: &str) -> CatalogApp {
    CatalogApp {
        id: app(slug),
        name: format!("{slug} (hosted)"),
        description: None,
        icon_url: Some(format!("https://hosted.example/{slug}.png")),
        categories: vec!["Hosted".to_owned()],
        products: Vec::new(),
        surfaces: None,
        availability: connectors_core::discovery::Availability::Available,
        provider: connectors_core::models::Provider::Pipedream,
    }
}

/// The hosted directory: two pages, `gmail, sentry` then `slack`, which can
/// go down.
#[derive(Default)]
struct FakeHosted {
    down: Arc<AtomicBool>,
}

#[async_trait::async_trait]
impl AppDirectory for FakeHosted {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        _search: Option<&str>,
        cursor: Option<&str>,
        _limit: u32,
    ) -> Result<CatalogPage, Report> {
        if self.down.load(Ordering::SeqCst) {
            return Err(rootcause::report!("the hosted directory is down"));
        }
        Ok(match cursor {
            None => CatalogPage {
                apps: vec![hosted_app("gmail"), hosted_app("sentry")],
                next_cursor: Some("page-2".to_owned()),
                incomplete: false,
            },
            Some("page-2") => CatalogPage {
                apps: vec![hosted_app("slack")],
                next_cursor: None,
                incomplete: false,
            },
            Some(other) => return Err(rootcause::report!("unknown cursor {other}")),
        })
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        if self.down.load(Ordering::SeqCst) {
            return Err(rootcause::report!("the hosted directory is down"));
        }
        Ok(["gmail", "sentry", "slack"]
            .contains(&app.as_str())
            .then(|| hosted_app(app.as_str())))
    }

    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        if self.down.load(Ordering::SeqCst) {
            return Err(rootcause::report!("the hosted directory is down"));
        }
        Ok(vec![AppTool {
            name: format!("{app}_action"),
            description: "A hosted action".to_owned(),
        }])
    }
}

type Merged = MergedAppDirectory<FakeOverlays, FakeHosted>;

/// `sentry` is overlaid; the native catalog is GitHub and Sentry.
fn merged() -> (Merged, Arc<AtomicBool>) {
    let overlays = FakeOverlays(Overlays::new([(
        app("sentry"),
        ServerUrl::parse("https://mcp.sentry.dev/mcp").unwrap(),
    )]));
    let shipped = ShippedMetadata::parse(
        r#"{"sentry": {"name": "Sentry", "description": "Error monitoring.", "icon_url": null, "categories": ["Developer Tools"]}}"#,
    )
    .unwrap();
    let native = Arc::new(NativeAppDirectory::new(overlays, Arc::new(shipped)));
    let snapshot = ShippedMetadata::parse(
        r#"{
            "gmail": {"name": "Gmail", "description": null, "icon_url": null, "categories": []},
            "sentry": {"name": "Sentry (hosted)", "description": null, "icon_url": null, "categories": []}
        }"#,
    )
    .unwrap();
    let offline = Arc::new(OfflineAppDirectory::new(native.clone(), &snapshot));
    let hosted = FakeHosted::default();
    let down = hosted.down.clone();

    (MergedAppDirectory::new(native, hosted, offline), down)
}

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

#[tokio::test]
async fn hosted_order_with_native_entries_in_place() {
    let (merged, _) = merged();

    let first = merged.search(&user(USER), None, None, 20).await.unwrap();
    let second = merged
        .search(&user(USER), None, first.next_cursor.as_deref(), 20)
        .await
        .unwrap();

    assert_eq!(ids(&first), vec!["gmail", "sentry"]);
    // Native wins for the app it serves: its own entry, not the hosted one.
    assert_eq!(first.apps[1].name, "Sentry");
    assert_eq!(first.apps[1].categories, vec!["Developer Tools".to_owned()]);
    assert_eq!(first.apps[0].name, "gmail (hosted)");
    assert_eq!(ids(&second), vec!["slack"]);
    // Every native app is one the hosted directory lists: no page past it.
    assert_eq!(second.next_cursor, None);
}

#[tokio::test]
async fn with_the_hosted_directory_down_the_fallback_answers() {
    let (merged, down) = merged();
    down.store(true, Ordering::SeqCst);

    let first = merged.search(&user(USER), None, None, 2).await.unwrap();
    let second = merged
        .search(&user(USER), None, first.next_cursor.as_deref(), 2)
        .await
        .unwrap();
    let sentry = merged.retrieve(&user(USER), &app("sentry")).await.unwrap();
    let gmail = merged
        .retrieve(&user(USER), &app("gmail"))
        .await
        .unwrap()
        .unwrap();

    // The native catalog, then the snapshot's apps it does not serve,
    // greyed out.
    assert_eq!(ids(&first), vec!["github", "sentry"]);
    assert!(first.apps[1].availability.is_available());
    assert_eq!(ids(&second), vec!["gmail"]);
    assert_eq!(
        second.apps[0].availability,
        Availability::TemporarilyUnavailable
    );
    assert_eq!(sentry.map(|sentry| sentry.name), Some("Sentry".to_owned()));
    assert_eq!(gmail.availability, Availability::TemporarilyUnavailable);
    assert!(
        merged
            .tools(&user(USER), &app("gmail"))
            .await
            .unwrap()
            .is_empty()
    );
    // Further into the hosted directory's pages, its failure is an error.
    assert!(
        merged
            .search(&user(USER), None, Some("hosted:page-2"), 2)
            .await
            .is_err()
    );
    assert!(
        merged
            .search(&user(USER), None, Some("page-2"), 2)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn lookups_go_to_the_native_catalog_first() {
    let (merged, _) = merged();

    let sentry = merged
        .retrieve(&user(USER), &app("sentry"))
        .await
        .unwrap()
        .unwrap();
    let gmail = merged
        .retrieve(&user(USER), &app("gmail"))
        .await
        .unwrap()
        .unwrap();
    let sentry_tools = merged.tools(&user(USER), &app("sentry")).await.unwrap();
    let gmail_tools = merged.tools(&user(USER), &app("gmail")).await.unwrap();

    assert_eq!(sentry.name, "Sentry");
    assert_eq!(gmail.name, "gmail (hosted)");
    // The hosted directory's actions are not what the native server offers.
    assert!(sentry_tools.is_empty());
    assert_eq!(gmail_tools.len(), 1);
}
