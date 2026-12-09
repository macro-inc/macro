//! The apps Composio serves: the toolkits of the project's enabled auth
//! configs, read from Composio through a short per-process cache. Creating an
//! auth config in Composio's dashboard turns its app on; deleting or
//! disabling it turns the app off within [`APPS_TTL`].
//!
//! One source per app ([`SOURCE_PRECEDENCE`]): a toolkit an app source above
//! Composio serves (Macro's own GitHub link, the connector, Nango) is
//! skipped, and logged naming the app and both sources.

use crate::app_directory::connector::ConnectorAppCatalog;
use crate::app_directory::native::ShippedMetadata;
use crate::composio::models::{AuthConfig, ComposioApp};
use crate::composio::source::ComposioVendor;
use connectors_core::catalog::{ComposioApps, NangoApps, SOURCE_PRECEDENCE, preferred_source};
use connectors_core::models::ConnectorId;
use connectors_core::ports::{ComposioAppsReader, SourceKind};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// How long one read of the auth configs is reused.
pub(crate) const APPS_TTL: Duration = Duration::from_secs(60);

/// The apps Composio serves, by app.
pub(crate) type ComposioAppMap = HashMap<ConnectorId, ComposioApp>;

/// The apps Composio serves, read from its auth configs and cached.
pub(crate) struct ComposioAppCatalog {
    vendor: Arc<dyn ComposioVendor>,
    shipped: Arc<ShippedMetadata>,
    /// Nango's allowlist, which is above Composio.
    nango: NangoApps,
    /// The connector's catalog, which is above Composio, when this process
    /// has the connector.
    connector: Option<Arc<dyn ConnectorAppCatalog>>,
    cache: Mutex<Option<(Arc<ComposioAppMap>, Instant)>>,
}

impl ComposioAppCatalog {
    /// The apps of `vendor`'s auth configs, named from `shipped`, less those
    /// `nango` or `connector` serve.
    pub(crate) fn new(
        vendor: Arc<dyn ComposioVendor>,
        shipped: Arc<ShippedMetadata>,
        nango: NangoApps,
        connector: Option<Arc<dyn ConnectorAppCatalog>>,
    ) -> Self {
        Self {
            vendor,
            shipped,
            nango,
            connector,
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

        let connector = self.connector_apps().await;
        let mut apps = ComposioAppMap::new();
        for config in by_toolkit.into_values() {
            let Ok(app) = ConnectorId::parse(config.toolkit.as_str()) else {
                tracing::warn!(
                    toolkit = config.toolkit.as_str(),
                    "skipping a Composio toolkit that is not an app id"
                );
                continue;
            };
            let mut serving = vec![SourceKind::Composio];
            if app == ConnectorId::github() {
                serving.push(SourceKind::GithubLink);
            }
            if connector.contains(&app) {
                serving.push(SourceKind::ConnectV2);
            }
            if self.nango.precedence(&app).is_some() {
                serving.push(SourceKind::Nango);
            }
            match preferred_source(&serving) {
                Some(SourceKind::Composio) => {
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
                served_by => tracing::warn!(
                    app = %app,
                    kept = ?served_by,
                    skipped = ?SourceKind::Composio,
                    "an app two sources serve: keeping the higher one ({SOURCE_PRECEDENCE:?})"
                ),
            }
        }
        apps
    }

    /// Every app the connector serves, or none when there is no connector or
    /// its catalog can't be read (the rules still put the connector first).
    async fn connector_apps(&self) -> HashSet<ConnectorId> {
        let Some(connector) = &self.connector else {
            return HashSet::new();
        };
        match connector.apps().await {
            Ok(listed) => listed.into_iter().flat_map(|app| app.ids).collect(),
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the connector's catalog; Composio's duplicates of it are left to the rules");
                HashSet::new()
            }
        }
    }
}

/// The catalog shared by the services, the source and the app directory.
#[derive(Clone)]
pub(crate) struct SharedComposioApps(pub(crate) Arc<ComposioAppCatalog>);

impl ComposioAppsReader for SharedComposioApps {
    async fn read(&self) -> ComposioApps {
        ComposioApps::new(self.0.apps().await.keys().cloned())
    }
}
