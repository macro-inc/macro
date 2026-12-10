use super::*;
use crate::app_directory::connector::ConnectorAppCatalog;
use crate::app_directory::connector::ConnectorCatalogApp;
use crate::composio::api::ProxyTarget;
use crate::composio::models::{AccountStatus, ComposioId, ConnectLink, ListedAccount, ToolSession};
use crate::hosted_apps::{APPS_READ_TIMEOUT, APPS_RETRY_AFTER, ConnectorApps};
use connectors_core::catalog::NangoApps;
use connectors_core::models::{ApiRequest, ApiResponse, Surfaces};
use http::HeaderMap;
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

/// The connector's catalog listing `slugs`, or failing.
struct Connector(Result<Vec<&'static str>, ()>);

#[async_trait::async_trait]
impl ConnectorAppCatalog for Connector {
    async fn apps(&self) -> Result<Vec<ConnectorCatalogApp>, Report> {
        let slugs = self
            .0
            .clone()
            .map_err(|()| rootcause::report!("catalog down"))?;
        Ok(slugs
            .into_iter()
            .map(|slug| ConnectorCatalogApp {
                ids: vec![app(slug)],
                name: slug.to_owned(),
                description: None,
                icon_url: None,
                products: Vec::new(),
                surfaces: Surfaces::new(true, true),
            })
            .collect())
    }
}

/// Composio's catalog below `connector`, beside `nango`.
fn catalog(
    vendor: Arc<Configs>,
    nango: NangoApps,
    connector: Option<Connector>,
) -> ComposioAppCatalog {
    let above = match connector {
        Some(connector) => Above::new().with(
            SourceKind::ConnectV2,
            Arc::new(ConnectorApps(Arc::new(connector))),
        ),
        None => Above::new(),
    };
    ComposioAppCatalog::new(
        vendor,
        Arc::new(MacroAppIds::load().unwrap()),
        Arc::new(ShippedMetadata::load().unwrap()),
        above,
        Some(Arc::new(nango)),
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
    let apps = catalog(vendor, NangoApps::default(), None).apps().await;

    assert_eq!(slugs(&apps), ["asana", "notion"]);
    let notion = &apps[&app("notion")];
    assert_eq!(notion.auth_config_id.as_str(), "ac_notion");
    assert_eq!(notion.toolkit.as_str(), "notion");
    assert_eq!(notion.name, "Notion");
}

#[tokio::test]
async fn a_toolkit_with_several_auth_configs_keeps_the_first_by_id() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_b", "notion"), config("ac_a", "notion")],
        ..Configs::default()
    });
    let apps = catalog(vendor, NangoApps::default(), None).apps().await;

    assert_eq!(apps[&app("notion")].auth_config_id.as_str(), "ac_a");
}

#[tokio::test]
async fn the_apps_are_read_once_within_the_cache_window() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_notion", "notion")],
        ..Configs::default()
    });
    let catalog = catalog(vendor.clone(), NangoApps::default(), None);

    catalog.apps().await;
    catalog.apps().await;
    assert!(catalog.app(&app("notion")).await.is_some());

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
    let catalog = Arc::new(catalog(vendor.clone(), NangoApps::default(), None));

    assert!(catalog.apps().await.is_empty());
    assert!(
        SharedComposioApps(Arc::clone(&catalog))
            .read()
            .await
            .apps()
            .next()
            .is_none()
    );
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
    let catalog = catalog(vendor.clone(), NangoApps::default(), None);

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

/// Macro's own GitHub link and the connector keep their apps. Nango has
/// its own flag, so an app Nango serves too stays here: per user, the rules
/// pick Nango only for users on `nango`.
#[tokio::test]
async fn only_the_flag_independent_sources_above_composio_skip_its_apps() {
    let vendor = Arc::new(Configs {
        configs: vec![
            config("ac_github", "github"),
            config("ac_linear", "linear"),
            config("ac_slack", "slack"),
            config("ac_teams", "microsoft_teams"),
            config("ac_asana", "asana"),
        ],
        ..Configs::default()
    });
    let nango = NangoApps::new([app("slack"), app("microsoft_teams")]);
    let apps = catalog(vendor, nango, Some(Connector(Ok(vec!["linear"]))))
        .apps()
        .await;

    assert_eq!(slugs(&apps), ["asana", "microsoft_teams", "slack"]);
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
    let apps = catalog(vendor, NangoApps::default(), None).apps().await;

    assert_eq!(
        slugs(&apps),
        ["google_calendar", "google_drive", "google_slides"]
    );
    let drive = &apps[&app("google_drive")];
    assert_eq!(drive.name, "Google Drive");
    assert_eq!(drive.toolkit.as_str(), "googledrive");
}

/// With the connector serving Google Drive, Composio's `googledrive` is its
/// duplicate and skipped.
#[tokio::test]
async fn a_toolkit_the_connector_serves_under_macros_id_is_skipped() {
    let vendor = Arc::new(Configs {
        configs: vec![
            config("ac_drive", "googledrive"),
            config("ac_asana", "asana"),
        ],
        ..Configs::default()
    });
    let apps = catalog(
        vendor,
        NangoApps::default(),
        Some(Connector(Ok(vec!["google_drive"]))),
    )
    .apps()
    .await;

    assert_eq!(slugs(&apps), ["asana"]);
}

/// With the connector's catalog unreadable, its duplicates stay listed here;
/// the rules still put the connector first for a user.
#[tokio::test]
async fn an_unreadable_connector_catalog_leaves_its_duplicates_to_the_rules() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_linear", "linear")],
        ..Configs::default()
    });
    let apps = catalog(vendor, NangoApps::default(), Some(Connector(Err(()))))
        .apps()
        .await;

    assert_eq!(slugs(&apps), ["linear"]);
}

#[tokio::test]
async fn a_toolkit_that_is_not_an_app_id_is_skipped() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_x", "Not-An-App"), config("ac_notion", "notion")],
        ..Configs::default()
    });
    let apps = catalog(vendor, NangoApps::default(), None).apps().await;

    assert_eq!(slugs(&apps), ["notion"]);
}
