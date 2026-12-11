use super::*;
use crate::api::ProxyTarget;
use crate::models::{AccountStatus, ComposioId, ConnectLink, ListedAccount, ToolSession};
use http::HeaderMap;
use integrations_core::models::{ApiRequest, ApiResponse};
use integrations_outbound::hosted_apps::{APPS_READ_TIMEOUT, APPS_RETRY_AFTER};
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn config(id: &str, toolkit: &str) -> AuthConfig {
    AuthConfig {
        id: ComposioId::parse(id).unwrap(),
        toolkit: ComposioId::parse(toolkit).unwrap(),
        logo: None,
    }
}

/// Composio with a fixed list of auth configs, counting reads; `down`
/// fails them and `slow` answers them only after a minute.
#[derive(Default)]
struct Configs {
    configs: Vec<AuthConfig>,
    down: AtomicBool,
    slow: AtomicBool,
    reads: AtomicUsize,
}

#[async_trait::async_trait]
impl ComposioVendor for Configs {
    async fn connect_link(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ComposioApp,
    ) -> Result<ConnectLink, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn accounts(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ComposioApp,
    ) -> Result<Vec<ListedAccount>, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn auth_configs(&self) -> Result<Vec<AuthConfig>, Report> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.slow.load(Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
        if self.down.load(Ordering::SeqCst) {
            return Err(rootcause::report!("Composio unavailable"));
        }
        Ok(self.configs.clone())
    }

    async fn statuses(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<HashMap<String, AccountStatus>, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn delete_account(&self, _account: &ComposioId) -> Result<(), Report> {
        Err(rootcause::report!("not called"))
    }

    async fn tool_session(
        &self,
        _user: &MacroUserIdStr<'static>,
        _toolkit: &ComposioId,
        _account: &ComposioId,
    ) -> Result<ToolSession, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn end_tool_session(&self, _session_id: &str) {}

    async fn dial(&self, _session: &ToolSession) -> Result<McpServer, Report> {
        Err(rootcause::report!("not called"))
    }

    fn mcp_headers(&self, _mcp_url: &url::Url) -> Result<HeaderMap, Report> {
        Ok(HeaderMap::new())
    }

    async fn proxy(
        &self,
        _target: &ProxyTarget,
        _request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        Err(rootcause::report!("not called"))
    }
}

/// Composio's catalog. Neither the connector nor Nango changes it: the
/// catalog rows decide which source serves an app.
fn catalog(vendor: Arc<Configs>) -> ComposioAppCatalog {
    ComposioAppCatalog::new(
        vendor,
        Arc::new(MacroAppIds::load().unwrap()),
        Arc::new(ShippedMetadata::load().unwrap()),
    )
}

fn slugs(apps: &ComposioAppMap) -> Vec<String> {
    let mut slugs: Vec<String> = apps.keys().map(|app| app.as_str().to_owned()).collect();
    slugs.sort();
    slugs
}

/// Each enabled auth config is its toolkit's app, under that config and
/// with Macro's name for the app.
#[tokio::test]
async fn auth_configs_are_the_apps() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_notion", "notion"), config("ac_asana", "asana")],
        ..Configs::default()
    });
    let apps = catalog(vendor).apps().await;

    assert_eq!(slugs(&apps), ["asana", "notion"]);
    let notion = &apps[&app("notion")];
    assert_eq!(notion.auth_config_id.as_str(), "ac_notion");
    assert_eq!(notion.toolkit.as_str(), "notion");
    assert_eq!(notion.name, "Notion");
}

/// Composio's `slackbot` toolkit is Macro's Slack, called by its own slug.
#[tokio::test]
async fn slackbot_is_slack() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_slackbot", "slackbot")],
        ..Configs::default()
    });
    let catalog = catalog(vendor);

    let slack = &catalog.apps().await[&app("slack")];
    assert_eq!(slack.toolkit.as_str(), "slackbot");
    assert_eq!(slack.name, "Slack");
    assert_eq!(
        catalog
            .slugs_of(&SourceAppId::parse("slackbot").unwrap())
            .await,
        ["slack", "slackbot"]
    );
}

#[tokio::test]
async fn a_toolkit_with_several_auth_configs_keeps_the_first_by_id() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_b", "notion"), config("ac_a", "notion")],
        ..Configs::default()
    });
    let apps = catalog(vendor).apps().await;

    assert_eq!(apps[&app("notion")].auth_config_id.as_str(), "ac_a");
}

#[tokio::test]
async fn the_apps_are_read_once_within_the_cache_window() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_notion", "notion")],
        ..Configs::default()
    });
    let catalog = catalog(vendor.clone());

    catalog.apps().await;
    catalog.apps().await;
    assert!(
        catalog
            .by_toolkit(&SourceAppId::parse("notion").unwrap())
            .await
            .is_some()
    );

    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);
}

/// Composio unreadable is no apps, kept for the retry window: asks within
/// it don't read Composio again, and the first after it gets the apps back.
#[tokio::test(start_paused = true)]
async fn an_outage_is_no_apps_until_the_retry_window_passes() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_notion", "notion")],
        ..Configs::default()
    });
    vendor.down.store(true, Ordering::SeqCst);
    let catalog = Arc::new(catalog(vendor.clone()));

    assert!(catalog.apps().await.is_empty());
    assert!(catalog.source_apps().await.is_empty());
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);

    vendor.down.store(false, Ordering::SeqCst);
    assert!(catalog.apps().await.is_empty(), "still within the window");
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);

    tokio::time::advance(APPS_RETRY_AFTER).await;
    let apps = catalog.apps().await;
    assert_eq!(slugs(&apps), ["notion"]);
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 2);
}

/// A Composio that hangs is no apps after the read timeout, not the HTTP
/// client's; asks within the retry window, and callers arriving together,
/// don't read it again.
#[tokio::test(start_paused = true)]
async fn a_slow_composio_is_no_apps_within_the_read_timeout() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_notion", "notion")],
        ..Configs::default()
    });
    vendor.slow.store(true, Ordering::SeqCst);
    let catalog = catalog(vendor.clone());

    let started = tokio::time::Instant::now();
    let (first, second) = futures::join!(catalog.apps(), catalog.apps());
    assert!(first.is_empty() && second.is_empty());
    assert!(started.elapsed() <= APPS_READ_TIMEOUT + std::time::Duration::from_millis(100));
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);

    assert!(catalog.apps().await.is_empty());
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);

    vendor.slow.store(false, Ordering::SeqCst);
    tokio::time::advance(APPS_RETRY_AFTER).await;
    assert_eq!(slugs(&*catalog.apps().await), ["notion"]);
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 2);
}

/// A toolkit is listed under Macro's app id, named as Macro names the app,
/// and still called by its own slug.
#[tokio::test]
async fn a_toolkit_is_listed_under_macros_app_id() {
    let vendor = Arc::new(Configs {
        configs: vec![
            config("ac_drive", "googledrive"),
            config("ac_calendar", "googlecalendar"),
            config("ac_slides", "googleslides"),
        ],
        ..Configs::default()
    });
    let apps = catalog(vendor).apps().await;

    assert_eq!(
        slugs(&apps),
        ["google_calendar", "google_drive", "google_slides"]
    );
    let drive = &apps[&app("google_drive")];
    assert_eq!(drive.name, "Google Drive");
    assert_eq!(drive.toolkit.as_str(), "googledrive");
}

/// Meta Ads' toolkit (`metaads`) is Macro's `meta_ads`, named "Meta Ads"
/// with Meta's own icon (not Composio's wordmark tile), and offered as MCP
/// tools and its API under the toolkit's slug.
#[tokio::test]
async fn meta_ads_is_listed_with_its_name_and_logo() {
    let logo = "https://logos.composio.dev/api/metaads";
    let meta_icon = ShippedMetadata::load()
        .unwrap()
        .app(&app("meta_ads"))
        .icon_url
        .unwrap();
    assert!(!meta_icon.contains("composio"), "{meta_icon}");
    let vendor = Arc::new(Configs {
        configs: vec![AuthConfig {
            logo: Some(logo.to_owned()),
            ..config("ac_meta", "metaads")
        }],
        ..Configs::default()
    });
    let catalog = catalog(vendor);

    let apps = catalog.apps().await;
    assert_eq!(slugs(&apps), ["meta_ads"]);
    let meta = &apps[&app("meta_ads")];
    assert_eq!(meta.name, "Meta Ads");
    assert_eq!(meta.toolkit.as_str(), "metaads");
    assert_eq!(toolkit_of_slug("meta_ads").unwrap().as_str(), "metaads");

    let listed = catalog.source_apps().await;
    let [source_app] = listed.as_slice() else {
        panic!("one app expected, got {listed:?}");
    };
    assert_eq!(source_app.id.as_str(), "metaads");
    assert_eq!(source_app.name.as_deref(), Some("Meta Ads"));
    assert_eq!(source_app.icon.as_str(), meta_icon);
    assert_eq!(
        source_app.endpoints,
        [EndpointName::mcp(), EndpointName::api()].into()
    );
}

/// An app Macro ships an icon for shows that icon; one it ships none for
/// shows the toolkit's logo from Composio.
#[tokio::test]
async fn the_shipped_icon_wins_over_composios_logo() {
    let with_logo = |id: &str, toolkit: &str| AuthConfig {
        logo: Some(format!("https://logos.composio.dev/api/{toolkit}")),
        ..config(id, toolkit)
    };
    let vendor = Arc::new(Configs {
        configs: vec![
            with_logo("ac_slack", "slack"),
            with_logo("ac_acme", "acmewidgets"),
        ],
        ..Configs::default()
    });
    let apps = catalog(vendor).apps().await;

    let slack = ShippedMetadata::load().unwrap().app(&app("slack")).icon_url;
    assert_eq!(Some(apps[&app("slack")].icon.as_str()), slack.as_deref());
    assert_eq!(
        apps[&app("acmewidgets")].icon.as_str(),
        "https://logos.composio.dev/api/acmewidgets"
    );
}

#[tokio::test]
async fn a_toolkit_that_is_not_an_app_id_is_skipped() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_x", "Not-An-App"), config("ac_notion", "notion")],
        ..Configs::default()
    });
    let apps = catalog(vendor).apps().await;

    assert_eq!(slugs(&apps), ["notion"]);
}
