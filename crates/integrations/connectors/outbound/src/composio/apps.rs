//! The apps Composio serves: the toolkits of the project's enabled auth
//! configs, read from Composio through a short per-process cache. Creating an
//! auth config in Composio's dashboard turns its app on; deleting or
//! disabling it turns the app off within [`APPS_TTL`](crate::hosted_apps::APPS_TTL).
//!
//! A toolkit's slug is not always Macro's app id (`googledrive` is
//! `google_drive`): [`TOOLKIT_APPS`] and [`MacroAppIds`] name it. Composio
//! is still called by the toolkit's own slug.
//!
//! One source per app (`SOURCE_PRECEDENCE`): a toolkit a flag-independent
//! source above Composio serves (Macro's own GitHub link, the connector) is
//! skipped, and logged naming the app and both sources ([`Above`]). Nango
//! has its own flag, so a toolkit Nango also serves stays listed (logged
//! once per read): per user, `counted_source` picks Nango only for users on
//! `nango`.
//!
//! A read that fails or takes longer than [`APPS_READ_TIMEOUT`](crate::hosted_apps::APPS_READ_TIMEOUT) is no apps
//! for [`APPS_RETRY_AFTER`](crate::hosted_apps::APPS_RETRY_AFTER) ([`AppsCache`]).

use crate::app_directory::native::ShippedMetadata;
use crate::composio::models::{AuthConfig, ComposioApp, TOOLKIT_APPS};
use crate::composio::source::ComposioVendor;
use crate::hosted_apps::{Above, AppsAbove, AppsCache, CacheRead, MacroAppIds, Served, bounded};
use connectors_core::catalog::ComposioApps;
use connectors_core::models::ConnectorId;
use connectors_core::ports::{HostedAppsReader, SourceKind};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The apps Composio serves, by app.
pub(crate) type ComposioAppMap = HashMap<ConnectorId, ComposioApp>;

/// The apps Composio serves, read from its auth configs and cached.
pub(crate) struct ComposioAppCatalog {
    vendor: Arc<dyn ComposioVendor>,
    ids: Arc<MacroAppIds>,
    shipped: Arc<ShippedMetadata>,
    /// The flag-independent app sources above Composio (the connector).
    above: Above,
    /// Nango's apps, when Nango is configured: only logged as overlapping.
    nango: Option<Arc<dyn AppsAbove>>,
    cache: AppsCache<ComposioAppMap>,
}

impl ComposioAppCatalog {
    /// The apps of `vendor`'s auth configs, named by `ids` and from
    /// `shipped`, less those a source `above` serves. An app `nango` also
    /// serves is kept, and logged.
    pub(crate) fn new(
        vendor: Arc<dyn ComposioVendor>,
        ids: Arc<MacroAppIds>,
        shipped: Arc<ShippedMetadata>,
        above: Above,
        nango: Option<Arc<dyn AppsAbove>>,
    ) -> Self {
        Self {
            vendor,
            ids,
            shipped,
            above,
            nango,
            cache: AppsCache::default(),
        }
    }

    /// The apps Composio serves now: cached for [`APPS_TTL`](crate::hosted_apps::APPS_TTL). Composio
    /// unreadable is no apps, logged and kept for [`APPS_RETRY_AFTER`](crate::hosted_apps::APPS_RETRY_AFTER).
    #[tracing::instrument(name = "composio.apps", skip_all, fields(cached = tracing::field::Empty, read_failed = tracing::field::Empty, apps = tracing::field::Empty))]
    pub(crate) async fn apps(&self) -> Arc<ComposioAppMap> {
        let (apps, outcome) = self
            .cache
            .get(async {
                let (configs, served) = futures::join!(
                    bounded("composio.auth_configs", self.vendor.auth_configs()),
                    self.above.read()
                );
                Some(self.build(configs?, &served).await)
            })
            .await;
        let span = tracing::Span::current();
        span.record("cached", outcome == CacheRead::Cached);
        span.record("read_failed", outcome == CacheRead::Failed);
        span.record("apps", apps.len());
        apps
    }

    /// The app `app`, if Composio serves it now.
    pub(crate) async fn app(&self, app: &ConnectorId) -> Option<ComposioApp> {
        self.apps().await.get(app).cloned()
    }

    /// One app per toolkit with an enabled auth config, keeping the first
    /// config by id where a toolkit has several (and the first toolkit where
    /// two name one app), and skipping a toolkit a flag-independent source
    /// above Composio serves.
    async fn build(&self, configs: Vec<AuthConfig>, served: &Served) -> ComposioAppMap {
        let mut by_toolkit: BTreeMap<String, AuthConfig> = BTreeMap::new();
        for config in configs {
            let toolkit = config.toolkit.as_str().to_owned();
            match by_toolkit.get(&toolkit) {
                Some(kept) if kept.id <= config.id => {
                    tracing::warn!(
                        toolkit,
                        "Composio has several enabled auth configs for one toolkit; using the first by id"
                    );
                }
                _ => {
                    by_toolkit.insert(toolkit, config);
                }
            }
        }

        let mut apps = ComposioAppMap::new();
        for config in by_toolkit.into_values() {
            let Some(app) = self.ids.app_for(config.toolkit.as_str(), TOOLKIT_APPS) else {
                tracing::warn!(
                    toolkit = config.toolkit.as_str(),
                    "skipping a Composio toolkit that is not an app id"
                );
                continue;
            };
            if apps.contains_key(&app) {
                tracing::warn!(app = %app, toolkit = config.toolkit.as_str(), "two Composio toolkits name one app; using the first");
                continue;
            }
            if !served.keeps(&app, SourceKind::Composio) {
                continue;
            }
            let name = self.shipped.app(&app).name;
            apps.insert(
                app.clone(),
                ComposioApp {
                    app,
                    auth_config_id: config.id,
                    toolkit: config.toolkit,
                    name,
                    logo: config.logo,
                },
            );
        }
        self.log_nango_overlap(&apps).await;
        apps
    }

    /// Log, once per read, the apps Nango serves too, as Nango last read
    /// them (never waiting on Nango): they stay here, and Nango counts for
    /// them for users on `nango`.
    async fn log_nango_overlap(&self, apps: &ComposioAppMap) {
        let Some(nango) = &self.nango else {
            return;
        };
        let nango = nango.apps_if_read().await;
        let mut overlap: Vec<&str> = apps
            .keys()
            .filter(|app| nango.contains(*app))
            .map(ConnectorId::as_str)
            .collect();
        if overlap.is_empty() {
            return;
        }
        overlap.sort_unstable();
        tracing::info!(
            apps = ?overlap,
            "Nango serves these Composio apps too; Nango counts for users on nango, Composio for the rest"
        );
    }
}

/// The catalog shared by the services, the source and the app directory.
#[derive(Clone)]
pub(crate) struct SharedComposioApps(pub(crate) Arc<ComposioAppCatalog>);

impl HostedAppsReader for SharedComposioApps {
    async fn read(&self) -> ComposioApps {
        ComposioApps::new(self.0.apps().await.keys().cloned())
    }
}

#[async_trait::async_trait]
impl AppsAbove for ComposioAppCatalog {
    async fn apps(&self) -> HashSet<ConnectorId> {
        ComposioAppCatalog::apps(self)
            .await
            .keys()
            .cloned()
            .collect()
    }

    async fn apps_with_logos(&self) -> HashMap<ConnectorId, Option<String>> {
        ComposioAppCatalog::apps(self)
            .await
            .iter()
            .map(|(id, app)| (id.clone(), app.logo.clone()))
            .collect()
    }
}
