//! The apps Composio serves: the toolkits of the project's enabled auth
//! configs, read from Composio through a short per-process cache. Creating an
//! auth config in Composio's dashboard turns its app on; deleting or
//! disabling it turns the app off within [`APPS_TTL`].
//!
//! One source per app (`SOURCE_PRECEDENCE`): a toolkit an app source above
//! Composio serves (Macro's own GitHub link, the connector, Nango) is
//! skipped, and logged naming the app and both sources ([`Above`]).

use crate::app_directory::native::ShippedMetadata;
use crate::composio::models::{AuthConfig, ComposioApp};
use crate::composio::source::ComposioVendor;
use crate::hosted_apps::{APPS_TTL, Above, AppsAbove};
use connectors_core::catalog::ComposioApps;
use connectors_core::models::ConnectorId;
use connectors_core::ports::{HostedAppsReader, SourceKind};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

#[cfg(test)]
mod test;

/// The apps Composio serves, by app.
pub(crate) type ComposioAppMap = HashMap<ConnectorId, ComposioApp>;

/// The apps Composio serves, read from its auth configs and cached.
pub(crate) struct ComposioAppCatalog {
    vendor: Arc<dyn ComposioVendor>,
    shipped: Arc<ShippedMetadata>,
    /// The app sources above Composio (the connector, Nango).
    above: Above,
    cache: Mutex<Option<(Arc<ComposioAppMap>, Instant)>>,
}

impl ComposioAppCatalog {
    /// The apps of `vendor`'s auth configs, named from `shipped`, less those
    /// a source `above` serves.
    pub(crate) fn new(
        vendor: Arc<dyn ComposioVendor>,
        shipped: Arc<ShippedMetadata>,
        above: Above,
    ) -> Self {
        Self {
            vendor,
            shipped,
            above,
            cache: Mutex::new(None),
        }
    }

    /// The apps Composio serves now: cached for [`APPS_TTL`]. Composio
    /// unreadable is no apps, logged and not cached, so the next ask tries
    /// again.
    #[tracing::instrument(name = "composio.apps", skip_all, fields(cached = tracing::field::Empty, apps = tracing::field::Empty))]
    pub(crate) async fn apps(&self) -> Arc<ComposioAppMap> {
        let span = tracing::Span::current();
        if let Some(apps) = self.fresh() {
            span.record("cached", true);
            span.record("apps", apps.len());
            return apps;
        }
        span.record("cached", false);

        let configs = match self.vendor.auth_configs().await {
            Ok(configs) => configs,
            Err(error) => {
                tracing::warn!(error = ?error, "could not read Composio's auth configs; Composio serves no apps until it can");
                span.record("apps", 0);
                return Arc::default();
            }
        };
        let apps = Arc::new(self.build(configs).await);
        span.record("apps", apps.len());
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Arc::clone(&apps), Instant::now()));
        apps
    }

    /// The app `app`, if Composio serves it now.
    pub(crate) async fn app(&self, app: &ConnectorId) -> Option<ComposioApp> {
        self.apps().await.get(app).cloned()
    }

    fn fresh(&self) -> Option<Arc<ComposioAppMap>> {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|(_, read_at)| read_at.elapsed() < APPS_TTL)
            .map(|(apps, _)| Arc::clone(apps))
    }

    /// One app per toolkit with an enabled auth config, keeping the first
    /// config by id where a toolkit has several, and skipping a toolkit an
    /// app source above Composio serves.
    async fn build(&self, configs: Vec<AuthConfig>) -> ComposioAppMap {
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

        let served = self.above.read().await;
        let mut apps = ComposioAppMap::new();
        for config in by_toolkit.into_values() {
            let Ok(app) = ConnectorId::parse(config.toolkit.as_str()) else {
                tracing::warn!(
                    toolkit = config.toolkit.as_str(),
                    "skipping a Composio toolkit that is not an app id"
                );
                continue;
            };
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
                },
            );
        }
        apps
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
}
