//! The apps Nango serves: the providers of the environment's integrations,
//! read from Nango through a short per-process cache. Creating an
//! integration in Nango's dashboard turns its app on; deleting it turns the
//! app off within [`APPS_TTL`].
//!
//! The app id is the provider's name with `-` as `_` (`microsoft-teams` is
//! `microsoft_teams`). API calls go through Nango's proxy under the
//! provider's `proxy.base_url`, read from Nango; a provider without a usable
//! one (none, not https, or one that depends on the connection) is skipped.
//!
//! One source per app (`SOURCE_PRECEDENCE`): an app a source above Nango
//! serves (Macro's own GitHub link, the connector) is skipped, and logged
//! naming the app and both sources ([`Above`]).

use crate::app_directory::native::ShippedMetadata;
use crate::hosted_apps::{APPS_TTL, Above, AppsAbove};
use crate::nango::models::{Integration, NangoApp};
use crate::nango::source::NangoVendor;
use connectors_core::catalog::NangoApps;
use connectors_core::models::ConnectorId;
use connectors_core::ports::{HostedAppsReader, SourceKind};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use url::Url;

#[cfg(test)]
mod test;

/// The apps Nango serves, by app.
pub(crate) type NangoAppMap = HashMap<ConnectorId, NangoApp>;

/// The apps Nango serves, read from its integrations and cached.
pub(crate) struct NangoAppCatalog {
    vendor: Arc<dyn NangoVendor>,
    shipped: Arc<ShippedMetadata>,
    /// The app sources above Nango (the connector).
    above: Above,
    cache: Mutex<Option<(Arc<NangoAppMap>, Instant)>>,
    /// Each provider's proxy base, once read: a provider's never changes.
    bases: Mutex<HashMap<String, Option<Url>>>,
}

impl NangoAppCatalog {
    /// The apps of `vendor`'s integrations, named from `shipped`, less those
    /// a source `above` serves.
    pub(crate) fn new(
        vendor: Arc<dyn NangoVendor>,
        shipped: Arc<ShippedMetadata>,
        above: Above,
    ) -> Self {
        Self {
            vendor,
            shipped,
            above,
            cache: Mutex::new(None),
            bases: Mutex::default(),
        }
    }

    /// The apps Nango serves now: cached for [`APPS_TTL`]. Nango unreadable
    /// is no apps, logged and not cached, so the next ask tries again.
    #[tracing::instrument(name = "nango.apps", skip_all, fields(cached = tracing::field::Empty, apps = tracing::field::Empty))]
    pub(crate) async fn apps(&self) -> Arc<NangoAppMap> {
        let span = tracing::Span::current();
        if let Some(apps) = self.fresh() {
            span.record("cached", true);
            span.record("apps", apps.len());
            return apps;
        }
        span.record("cached", false);

        let integrations = match self.vendor.integrations().await {
            Ok(integrations) => integrations,
            Err(error) => {
                tracing::warn!(error = ?error, "could not read Nango's integrations; Nango serves no apps until it can");
                span.record("apps", 0);
                return Arc::default();
            }
        };
        let apps = Arc::new(self.build(integrations).await);
        span.record("apps", apps.len());
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Arc::clone(&apps), Instant::now()));
        apps
    }

    /// The app `app`, if Nango serves it now.
    pub(crate) async fn app(&self, app: &ConnectorId) -> Option<NangoApp> {
        self.apps().await.get(app).cloned()
    }

    fn fresh(&self) -> Option<Arc<NangoAppMap>> {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|(_, read_at)| read_at.elapsed() < APPS_TTL)
            .map(|(apps, _)| Arc::clone(apps))
    }

    /// One app per provider with an integration, keeping the first
    /// integration by key where a provider has several, and skipping an app
    /// a source above Nango serves or whose provider has no usable base.
    async fn build(&self, integrations: Vec<Integration>) -> NangoAppMap {
        let mut by_app: BTreeMap<ConnectorId, Integration> = BTreeMap::new();
        for integration in integrations {
            let Ok(app) = ConnectorId::parse(&integration.provider.replace('-', "_")) else {
                tracing::warn!(
                    provider = integration.provider,
                    "skipping a Nango provider that is not an app id"
                );
                continue;
            };
            match by_app.get(&app) {
                Some(kept) if kept.key.as_str() <= integration.key.as_str() => {
                    tracing::warn!(app = %app, "Nango has several integrations for one app; using the first by key");
                }
                _ => {
                    by_app.insert(app, integration);
                }
            }
        }

        let served = self.above.read().await;
        let mut apps = NangoAppMap::new();
        for (app, integration) in by_app {
            if !served.keeps(&app, SourceKind::Nango) {
                continue;
            }
            let Some(api_base) = self.base(&integration.provider).await else {
                tracing::warn!(app = %app, "skipping a Nango app whose provider has no usable API base");
                continue;
            };
            let name = self.shipped.app(&app).name;
            apps.insert(
                app.clone(),
                NangoApp {
                    app,
                    integration_key: integration.key,
                    api_base,
                    name,
                },
            );
        }
        apps
    }

    /// `provider`'s proxy base, read once and kept; a failed read is not
    /// kept, so the next refresh asks again.
    async fn base(&self, provider: &str) -> Option<Url> {
        if let Some(base) = self
            .bases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(provider)
        {
            return base.clone();
        }
        match self.vendor.provider_base(provider).await {
            Ok(base) => {
                self.bases
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(provider.to_owned(), base.clone());
                base
            }
            Err(error) => {
                tracing::warn!(error = ?error, provider, "could not read a Nango provider");
                None
            }
        }
    }
}

/// The catalog shared by the services, the source, the app directory and
/// Composio (which is below Nango).
#[derive(Clone)]
pub(crate) struct SharedNangoApps(pub(crate) Arc<NangoAppCatalog>);

impl HostedAppsReader for SharedNangoApps {
    async fn read(&self) -> NangoApps {
        NangoApps::new(self.0.apps().await.keys().cloned())
    }
}

#[async_trait::async_trait]
impl AppsAbove for NangoAppCatalog {
    async fn apps(&self) -> HashSet<ConnectorId> {
        NangoAppCatalog::apps(self).await.keys().cloned().collect()
    }
}
