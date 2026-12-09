use super::*;
use crate::app_directory::connector::{ConnectorAppCatalog, ConnectorCatalogApp};
use crate::hosted_apps::ConnectorApps;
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
    }
}

/// Nango with a fixed list of integrations, counting reads; `down` fails
/// them. Every provider's base is `https://api.<provider>.example`, except
/// `templated`, whose base depends on the connection.
#[derive(Default)]
struct Integrations {
    integrations: Vec<Integration>,
    down: AtomicBool,
    reads: AtomicUsize,
    provider_reads: AtomicUsize,
}

#[async_trait::async_trait]
impl NangoVendor for Integrations {
    async fn integrations(&self) -> Result<Vec<Integration>, Report> {
        self.reads.fetch_add(1, Ordering::SeqCst);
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
    NangoAppCatalog::new(vendor, Arc::new(ShippedMetadata::load().unwrap()), above)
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

/// Nango unreadable is no apps, and not cached: the next ask reads again
/// and gets them back.
#[tokio::test]
async fn an_outage_is_no_apps_and_is_not_cached() {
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

    vendor.down.store(false, Ordering::SeqCst);
    let apps = catalog.apps().await;
    assert_eq!(slugs(&apps), ["hubspot"]);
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
