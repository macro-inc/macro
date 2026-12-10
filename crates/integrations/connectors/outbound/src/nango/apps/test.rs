use super::*;
use crate::app_directory::connector::{ConnectorAppCatalog, ConnectorCatalogApp};
use crate::hosted_apps::{APPS_READ_TIMEOUT, APPS_RETRY_AFTER, ConnectorApps};
use crate::nango::api::ProxyTarget;
use crate::nango::models::{
    AgentSession, ConnectSession, IntegrationKey, ListedConnection, NangoConnectionId,
};
use connectors_core::models::{ApiBytesResponse, ApiRequest, ApiResponse, Surfaces};
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn integration(key: &str, provider: &str) -> Integration {
    Integration {
        key: IntegrationKey::parse(key).unwrap(),
        provider: provider.to_owned(),
        logo: None,
    }
}

/// Nango with a fixed list of integrations, counting reads; `down` fails
/// them and `slow` answers them after a minute. Every provider's base is
/// `https://api.<provider>.example`, except `templated`, whose base depends
/// on the connection, and `hanging`, which never answers in time.
#[derive(Default)]
struct Integrations {
    integrations: Vec<Integration>,
    down: AtomicBool,
    slow: AtomicBool,
    reads: AtomicUsize,
    provider_reads: AtomicUsize,
}

#[async_trait::async_trait]
impl NangoVendor for Integrations {
    async fn integrations(&self) -> Result<Vec<Integration>, Report> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.slow.load(Ordering::SeqCst) {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
        if self.down.load(Ordering::SeqCst) {
            return Err(rootcause::report!("Nango unavailable"));
        }
        Ok(self.integrations.clone())
    }

    async fn provider_base(&self, provider: &str) -> Result<Option<Url>, Report> {
        self.provider_reads.fetch_add(1, Ordering::SeqCst);
        if provider == "templated" {
            return Ok(None);
        }
        if provider == "hanging" {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
        Ok(Some(
            Url::parse(&format!("https://api.{provider}.example")).unwrap(),
        ))
    }

    async fn connect_session(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &NangoApp,
    ) -> Result<ConnectSession, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn connections(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &NangoApp,
    ) -> Result<Vec<ListedConnection>, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn delete_connection(
        &self,
        _integration_key: &IntegrationKey,
        _connection_id: &NangoConnectionId,
    ) -> Result<(), Report> {
        Err(rootcause::report!("not called"))
    }

    async fn agent_session(
        &self,
        _integration_key: &IntegrationKey,
        _connection_id: &NangoConnectionId,
        _pinned: &[&str],
    ) -> Result<AgentSession, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn end_agent_session(&self, _session_id: &str) {}

    async fn dial(&self, _session: &AgentSession) -> Result<McpServer, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn proxy(
        &self,
        _target: &ProxyTarget,
        _request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        Err(rootcause::report!("not called"))
    }

    async fn proxy_bytes(
        &self,
        _target: &ProxyTarget,
        _request: ApiRequest,
        _limit: u64,
    ) -> Result<ApiBytesResponse, Report> {
        Err(rootcause::report!("not called"))
    }
}

/// The connector's catalog listing `slugs`.
struct Connector(Vec<&'static str>);

#[async_trait::async_trait]
impl ConnectorAppCatalog for Connector {
    async fn apps(&self) -> Result<Vec<ConnectorCatalogApp>, Report> {
        Ok(self
            .0
            .iter()
            .map(|slug| ConnectorCatalogApp {
                ids: vec![app(slug)],
                name: (*slug).to_owned(),
                description: None,
                icon_url: None,
                products: Vec::new(),
                surfaces: Surfaces::new(true, true),
            })
            .collect())
    }
}

fn catalog(vendor: Arc<Integrations>, connector: Option<Connector>) -> NangoAppCatalog {
    let above = match connector {
        Some(connector) => Above::new().with(
            SourceKind::ConnectV2,
            Arc::new(ConnectorApps(Arc::new(connector))),
        ),
        None => Above::new(),
    };
    NangoAppCatalog::new(
        vendor,
        Arc::new(MacroAppIds::load().unwrap()),
        Arc::new(ShippedMetadata::load().unwrap()),
        above,
    )
}

fn slugs(apps: &NangoAppMap) -> Vec<String> {
    let mut slugs: Vec<String> = apps.keys().map(|app| app.as_str().to_owned()).collect();
    slugs.sort();
    slugs
}

/// Each integration is its provider's app (`-` as `_`), under that
/// integration, with the provider's proxy base and Macro's name for the app.
#[tokio::test]
async fn integrations_are_the_apps() {
    let vendor = Arc::new(Integrations {
        integrations: vec![
            integration("hubspot", "hubspot"),
            integration("teams", "microsoft-teams"),
        ],
        ..Integrations::default()
    });
    let apps = catalog(vendor, None).apps().await;

    assert_eq!(slugs(&apps), ["hubspot", "microsoft_teams"]);
    let teams = &apps[&app("microsoft_teams")];
    assert_eq!(teams.integration_key.as_str(), "teams");
    assert_eq!(
        teams.api_base.as_str(),
        "https://api.microsoft-teams.example/"
    );
    assert_eq!(apps[&app("hubspot")].name, "HubSpot");
}

#[tokio::test]
async fn a_provider_with_several_integrations_keeps_the_first_by_key() {
    let vendor = Arc::new(Integrations {
        integrations: vec![
            integration("hubspot-b", "hubspot"),
            integration("hubspot-a", "hubspot"),
        ],
        ..Integrations::default()
    });
    let apps = catalog(vendor, None).apps().await;

    assert_eq!(apps[&app("hubspot")].integration_key.as_str(), "hubspot-a");
}

/// The apps and each provider's base are read once within the cache window.
#[tokio::test]
async fn the_apps_are_read_once_within_the_cache_window() {
    let vendor = Arc::new(Integrations {
        integrations: vec![integration("hubspot", "hubspot")],
        ..Integrations::default()
    });
    let catalog = catalog(vendor.clone(), None);

    catalog.apps().await;
    catalog.apps().await;
    assert!(catalog.app(&app("hubspot")).await.is_some());

    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);
    assert_eq!(vendor.provider_reads.load(Ordering::SeqCst), 1);
}

/// Nango unreadable is no apps, kept for the retry window: asks within it
/// don't read Nango again, and the first after it gets the apps back.
#[tokio::test(start_paused = true)]
async fn an_outage_is_no_apps_until_the_retry_window_passes() {
    let vendor = Arc::new(Integrations {
        integrations: vec![integration("hubspot", "hubspot")],
        ..Integrations::default()
    });
    vendor.down.store(true, Ordering::SeqCst);
    let catalog = Arc::new(catalog(vendor.clone(), None));

    assert!(catalog.apps().await.is_empty());
    assert!(
        SharedNangoApps(Arc::clone(&catalog))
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
    assert_eq!(slugs(&apps), ["hubspot"]);
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 2);
}

/// A Nango that hangs is no apps after the read timeout; asks within the
/// retry window, and callers arriving together, don't read it again.
#[tokio::test(start_paused = true)]
async fn a_slow_nango_is_no_apps_within_the_read_timeout() {
    let vendor = Arc::new(Integrations {
        integrations: vec![integration("hubspot", "hubspot")],
        ..Integrations::default()
    });
    vendor.slow.store(true, Ordering::SeqCst);
    let catalog = catalog(vendor.clone(), None);

    let started = tokio::time::Instant::now();
    let (first, second) = futures::join!(catalog.apps(), catalog.apps());
    assert!(first.is_empty() && second.is_empty());
    assert!(started.elapsed() <= APPS_READ_TIMEOUT + std::time::Duration::from_millis(100));
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);

    assert!(catalog.apps().await.is_empty());
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);

    vendor.slow.store(false, Ordering::SeqCst);
    tokio::time::advance(APPS_RETRY_AFTER).await;
    assert_eq!(slugs(&*catalog.apps().await), ["hubspot"]);
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 2);
}

/// A provider read that hangs skips that app after the read timeout, read
/// alongside the others; the rest are served.
#[tokio::test(start_paused = true)]
async fn a_hanging_provider_read_skips_only_its_app() {
    let vendor = Arc::new(Integrations {
        integrations: vec![
            integration("hanging", "hanging"),
            integration("hubspot", "hubspot"),
        ],
        ..Integrations::default()
    });
    let catalog = catalog(vendor, None);

    let started = tokio::time::Instant::now();
    let apps = catalog.apps().await;

    assert_eq!(slugs(&apps), ["hubspot"]);
    assert!(started.elapsed() <= APPS_READ_TIMEOUT + std::time::Duration::from_millis(100));
}

/// A provider is listed under Macro's app id (`google-mail` is `gmail`),
/// and Nango is still called by the integration's key and provider.
#[tokio::test]
async fn a_provider_is_listed_under_macros_app_id() {
    let vendor = Arc::new(Integrations {
        integrations: vec![
            integration("gmail-prod", "google-mail"),
            integration("sheets", "google-sheet"),
            integration("drive", "google-drive"),
        ],
        ..Integrations::default()
    });
    let apps = catalog(vendor, None).apps().await;

    assert_eq!(slugs(&apps), ["gmail", "google_drive", "google_sheets"]);
    let gmail = &apps[&app("gmail")];
    assert_eq!(gmail.integration_key.as_str(), "gmail-prod");
    assert_eq!(gmail.api_base.as_str(), "https://api.google-mail.example/");
    assert_eq!(gmail.name, "Gmail");
}

/// The sources above Nango keep their apps: Macro's own GitHub link and the
/// connector.
#[tokio::test]
async fn an_app_a_source_above_nango_serves_is_skipped() {
    let vendor = Arc::new(Integrations {
        integrations: vec![
            integration("github", "github"),
            integration("slack", "slack"),
            integration("hubspot", "hubspot"),
        ],
        ..Integrations::default()
    });
    let apps = catalog(vendor, Some(Connector(vec!["slack"]))).apps().await;

    assert_eq!(slugs(&apps), ["hubspot"]);
}

#[tokio::test]
async fn a_provider_without_a_usable_base_or_app_id_is_skipped() {
    let vendor = Arc::new(Integrations {
        integrations: vec![
            integration("templated", "templated"),
            integration("odd", "Not.An.App"),
            integration("hubspot", "hubspot"),
        ],
        ..Integrations::default()
    });
    let apps = catalog(vendor, None).apps().await;

    assert_eq!(slugs(&apps), ["hubspot"]);
}

/// Nango's apps as Composio's overlap log sees them: what was last read,
/// never a read of Nango.
#[tokio::test]
async fn the_overlap_view_never_reads_nango() {
    let vendor = Arc::new(Integrations {
        integrations: vec![integration("hubspot", "hubspot")],
        ..Integrations::default()
    });
    let catalog = catalog(vendor.clone(), None);

    assert!(AppsAbove::apps_if_read(&catalog).await.is_empty());
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 0);

    catalog.apps().await;
    assert_eq!(
        AppsAbove::apps_if_read(&catalog).await,
        HashSet::from([app("hubspot")])
    );
    assert_eq!(vendor.reads.load(Ordering::SeqCst), 1);
}

/// A connector catalog that hangs costs Nango's read the read timeout, not
/// the connector's: its duplicates are left to the rules.
#[tokio::test(start_paused = true)]
async fn a_hanging_connector_catalog_is_bounded() {
    struct Hanging;
    #[async_trait::async_trait]
    impl ConnectorAppCatalog for Hanging {
        async fn apps(&self) -> Result<Vec<ConnectorCatalogApp>, Report> {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            Ok(Vec::new())
        }
    }
    let vendor = Arc::new(Integrations {
        integrations: vec![integration("hubspot", "hubspot")],
        ..Integrations::default()
    });
    let catalog = NangoAppCatalog::new(
        vendor,
        Arc::new(MacroAppIds::load().unwrap()),
        Arc::new(ShippedMetadata::load().unwrap()),
        Above::new().with(
            SourceKind::ConnectV2,
            Arc::new(ConnectorApps(Arc::new(Hanging))),
        ),
    );

    let started = tokio::time::Instant::now();
    assert_eq!(slugs(&*catalog.apps().await), ["hubspot"]);
    assert!(started.elapsed() <= APPS_READ_TIMEOUT + std::time::Duration::from_millis(100));
}
