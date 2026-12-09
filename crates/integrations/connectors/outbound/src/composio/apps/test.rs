use super::*;
use crate::app_directory::connector::ConnectorAppCatalog;
use crate::app_directory::connector::ConnectorCatalogApp;
use crate::composio::api::ProxyTarget;
use crate::composio::models::{AccountStatus, ComposioId, ConnectLink, ListedAccount, ToolSession};
use crate::hosted_apps::ConnectorApps;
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
    }
}

/// Composio with a fixed list of auth configs, counting reads; `down`
/// fails them.
#[derive(Default)]
struct Configs {
    configs: Vec<AuthConfig>,
    down: AtomicBool,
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

    fn mcp_headers(&self) -> Result<HeaderMap, Report> {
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
                surfaces: Surfaces::new(true, true),
            })
            .collect())
    }
}

fn catalog(
    vendor: Arc<Configs>,
    nango: NangoApps,
    connector: Option<Connector>,
) -> ComposioAppCatalog {
    let mut above = Above::new();
    if let Some(connector) = connector {
        above = above.with(
            SourceKind::ConnectV2,
            Arc::new(ConnectorApps(Arc::new(connector))),
        );
    }
    let above = above.with(SourceKind::Nango, Arc::new(nango));
    ComposioAppCatalog::new(vendor, Arc::new(ShippedMetadata::load().unwrap()), above)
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

/// Composio unreadable is no apps, and not cached: the next ask reads again
/// and gets them back.
#[tokio::test]
async fn an_outage_is_no_apps_and_is_not_cached() {
    let vendor = Arc::new(Configs {
        configs: vec![config("ac_notion", "notion")],
        ..Configs::default()
    });
    vendor.down.store(true, Ordering::SeqCst);
    let catalog = catalog(vendor.clone(), NangoApps::default(), None);

    assert!(catalog.apps().await.is_empty());
    assert!(
        SharedComposioApps(Arc::new(self::catalog(
            vendor.clone(),
            NangoApps::default(),
            None
        )))
        .read()
        .await
        .apps()
        .next()
        .is_none()
    );

    vendor.down.store(false, Ordering::SeqCst);
    let apps = catalog.apps().await;
    assert_eq!(slugs(&apps), ["notion"]);
}

/// Each source above Composio keeps its app: Macro's own GitHub link, the
/// connector and Nango (over or under the connector).
#[tokio::test]
async fn an_app_a_source_above_composio_serves_is_skipped() {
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
