//! The apps Nango serves: the providers of the environment's integrations,
//! read from Nango through a short per-process cache. Creating an
//! integration in Nango's dashboard turns its app on; deleting it turns the
//! app off within [`APPS_TTL`](crate::hosted_apps::APPS_TTL).
//!
//! The app id is the provider's [`PROVIDER_APPS`] entry, or its name with
//! `-` as `_` (`microsoft-teams` is `microsoft_teams`), or the one Macro app
//! id that is the same without `_` and `-` ([`MacroAppIds`]). Nango is
//! still called by the integration's key and the provider's name. API calls
//! go through Nango's proxy under the provider's `proxy.base_url`, read from
//! Nango; a provider without a usable one (none, not https, or one that
//! depends on the connection) is skipped.
//!
//! One source per app (`SOURCE_PRECEDENCE`): an app a source above Nango
//! serves (Macro's own GitHub link, the connector) is skipped, and logged
//! naming the app and both sources ([`Above`]).
//!
//! The integrations read, and each provider read, are bounded by
//! [`APPS_READ_TIMEOUT`](crate::hosted_apps::APPS_READ_TIMEOUT); a failed
//! integrations read is no apps for
//! [`APPS_RETRY_AFTER`](crate::hosted_apps::APPS_RETRY_AFTER)
//! ([`AppsCache`]).

use crate::app_directory::native::ShippedMetadata;
use crate::hosted_apps::{Above, AppsAbove, AppsCache, CacheRead, MacroAppIds, Served, bounded};
use crate::nango::models::{Integration, NangoApp, PROVIDER_APPS};
use crate::nango::source::NangoVendor;
use connectors_core::catalog::NangoApps;
use connectors_core::models::ConnectorId;
use connectors_core::ports::{HostedAppsReader, SourceKind};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use url::Url;

#[cfg(test)]
mod test;

/// The apps Nango serves, by app.
pub(crate) type NangoAppMap = HashMap<ConnectorId, NangoApp>;

/// The apps Nango serves, read from its integrations and cached.
pub(crate) struct NangoAppCatalog {
    vendor: Arc<dyn NangoVendor>,
    ids: Arc<MacroAppIds>,
    shipped: Arc<ShippedMetadata>,
    /// The app sources above Nango (the connector).
    above: Above,
    cache: AppsCache<NangoAppMap>,
    /// Each provider's proxy base, once read: a provider's never changes.
    bases: Mutex<HashMap<String, Option<Url>>>,
}

impl NangoAppCatalog {
    /// The apps of `vendor`'s integrations, named by `ids` and from
    /// `shipped`, less those a source `above` serves.
    pub(crate) fn new(
        vendor: Arc<dyn NangoVendor>,
        ids: Arc<MacroAppIds>,
        shipped: Arc<ShippedMetadata>,
        above: Above,
    ) -> Self {
        Self {
            vendor,
            ids,
            shipped,
            above,
            cache: AppsCache::default(),
            bases: Mutex::default(),
        }
    }

    /// The apps Nango serves now: cached for
    /// [`APPS_TTL`](crate::hosted_apps::APPS_TTL). Nango unreadable is no
    /// apps, logged and kept for
    /// [`APPS_RETRY_AFTER`](crate::hosted_apps::APPS_RETRY_AFTER).
    #[tracing::instrument(name = "nango.apps", skip_all, fields(cached = tracing::field::Empty, read_failed = tracing::field::Empty, apps = tracing::field::Empty))]
    pub(crate) async fn apps(&self) -> Arc<NangoAppMap> {
        let (apps, outcome) = self
            .cache
            .get(async {
                let (integrations, served) = futures::join!(
                    bounded("nango.integrations", self.vendor.integrations()),
                    self.above.read()
                );
                Some(self.build(integrations?, &served).await)
            })
            .await;
        let span = tracing::Span::current();
        span.record("cached", outcome == CacheRead::Cached);
        span.record("read_failed", outcome == CacheRead::Failed);
        span.record("apps", apps.len());
        apps
    }

    /// The app `app`, if Nango serves it now.
    pub(crate) async fn app(&self, app: &ConnectorId) -> Option<NangoApp> {
        self.apps().await.get(app).cloned()
    }

    /// One app per provider with an integration, keeping the first
    /// integration by key where a provider has several, and skipping an app
    /// a source above Nango serves or whose provider has no usable base.
    /// Providers are read together.
    async fn build(&self, integrations: Vec<Integration>, served: &Served) -> NangoAppMap {
        let mut by_app: BTreeMap<ConnectorId, Integration> = BTreeMap::new();
        for integration in integrations {
            let Some(app) = self.ids.app_for(&integration.provider, PROVIDER_APPS) else {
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

        let kept: Vec<(ConnectorId, Integration)> = by_app
            .into_iter()
            .filter(|(app, _)| served.keeps(app, SourceKind::Nango))
            .collect();
        let bases = futures::future::join_all(
            kept.iter()
                .map(|(_, integration)| self.base(&integration.provider)),
        )
        .await;

        let mut apps = NangoAppMap::new();
        for ((app, integration), api_base) in kept.into_iter().zip(bases) {
            let Some(api_base) = api_base else {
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
                    logo: integration.logo,
                },
            );
        }
        apps
    }

    /// `provider`'s proxy base, read once and kept; a failed or timed-out
    /// read is not kept, so the next refresh asks again.
    async fn base(&self, provider: &str) -> Option<Url> {
        if let Some(base) = self
            .bases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(provider)
        {
            return base.clone();
        }
        let base = bounded("nango.provider", self.vendor.provider_base(provider)).await?;
        self.bases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(provider.to_owned(), base.clone());
        base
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

    async fn apps_with_logos(&self) -> HashMap<ConnectorId, Option<String>> {
        NangoAppCatalog::apps(self)
            .await
            .iter()
            .map(|(id, app)| (id.clone(), app.logo.clone()))
            .collect()
    }

    async fn apps_if_read(&self) -> HashSet<ConnectorId> {
        self.cache
            .peek()
            .map(|apps| apps.keys().cloned().collect())
            .unwrap_or_default()
    }
}
