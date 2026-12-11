//! The apps Nango serves: the providers of the environment's integrations,
//! read from Nango through a short per-process cache. Creating an
//! integration in Nango's dashboard turns its app on; deleting it turns the
//! app off within [`APPS_TTL`](integrations_outbound::hosted_apps::APPS_TTL).
//!
//! The app id is the provider's [`PROVIDER_APPS`] entry, or its name with
//! `-` as `_` (`microsoft-teams` is `microsoft_teams`), or the one Macro app
//! id that is the same without `_` and `-` ([`MacroAppIds`]). Nango is
//! still called by the integration's key and the provider's name. API calls
//! go through Nango's proxy under the provider's `proxy.base_url`, read from
//! Nango; a provider without a usable one (none, not https, or one that
//! depends on the connection) is skipped.
//!
//! Which source serves an app is the catalog rows' call, not this list's:
//! it is Nango's own catalog (the source's `apps()`), by integration key,
//! which only checks that a row's Nango integration exists.
//!
//! The integrations read, and each provider read, are bounded by
//! [`APPS_READ_TIMEOUT`](integrations_outbound::hosted_apps::APPS_READ_TIMEOUT); a failed
//! integrations read is no apps for
//! [`APPS_RETRY_AFTER`](integrations_outbound::hosted_apps::APPS_RETRY_AFTER)
//! ([`AppsCache`]).

use crate::models::{Integration, NangoApp, PROVIDER_APPS};
use crate::source::NangoVendor;
use integrations_core::models::ConnectorId;
use integrations_core::serving::{EndpointName, SourceApp, SourceAppId};
use integrations_outbound::app_metadata::ShippedMetadata;
use integrations_outbound::hosted_apps::{AppsCache, CacheRead, MacroAppIds, bounded};
use integrations_outbound::icons;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use url::Url;

#[cfg(test)]
mod test;

/// The apps Nango serves, by app.
pub type NangoAppMap = HashMap<ConnectorId, NangoApp>;

/// The apps Nango serves, read from its integrations and cached.
pub struct NangoAppCatalog {
    vendor: Arc<dyn NangoVendor>,
    ids: Arc<MacroAppIds>,
    shipped: Arc<ShippedMetadata>,
    cache: AppsCache<NangoAppMap>,
    /// Each provider's proxy base, once read: a provider's never changes.
    bases: Mutex<HashMap<String, Option<Url>>>,
}

impl NangoAppCatalog {
    /// The apps of `vendor`'s integrations, named by `ids` and from
    /// `shipped`.
    pub fn new(
        vendor: Arc<dyn NangoVendor>,
        ids: Arc<MacroAppIds>,
        shipped: Arc<ShippedMetadata>,
    ) -> Self {
        Self {
            vendor,
            ids,
            shipped,
            cache: AppsCache::default(),
            bases: Mutex::default(),
        }
    }

    /// The apps Nango serves now: cached for
    /// [`APPS_TTL`](integrations_outbound::hosted_apps::APPS_TTL). Nango unreadable is no
    /// apps, logged and kept for
    /// [`APPS_RETRY_AFTER`](integrations_outbound::hosted_apps::APPS_RETRY_AFTER).
    #[tracing::instrument(name = "nango.apps", skip_all, fields(cached = tracing::field::Empty, read_failed = tracing::field::Empty, apps = tracing::field::Empty))]
    pub async fn apps(&self) -> Arc<NangoAppMap> {
        let (apps, outcome) = self
            .cache
            .get(async {
                let integrations = bounded("nango.integrations", self.vendor.integrations()).await;
                Some(self.build(integrations?).await)
            })
            .await;
        let span = tracing::Span::current();
        span.record("cached", outcome == CacheRead::Cached);
        span.record("read_failed", outcome == CacheRead::Failed);
        span.record("apps", apps.len());
        apps
    }

    /// The app integration `key` is for, if Nango has it now.
    pub async fn by_key(&self, key: &SourceAppId) -> Option<NangoApp> {
        self.apps()
            .await
            .values()
            .find(|app| app.integration_key.as_str() == key.as_str())
            .cloned()
    }

    /// One app per provider with an integration, keeping the first
    /// integration by key where a provider has several, and skipping an app
    /// whose provider has no usable base. Providers are read together.
    async fn build(&self, integrations: Vec<Integration>) -> NangoAppMap {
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

        let kept: Vec<(ConnectorId, Integration)> = by_app.into_iter().collect();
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
            let icon = icons::vendor_or_monogram(integration.logo.as_deref(), &name);
            apps.insert(
                app.clone(),
                NangoApp {
                    app,
                    integration_key: integration.key,
                    api_base,
                    name,
                    icon,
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

impl NangoAppCatalog {
    /// Nango's own catalog: its integrations, by key, each with MCP tools
    /// (an agent session) and its REST API (Nango's proxy).
    pub async fn source_apps(&self) -> Vec<SourceApp> {
        let mut apps: Vec<SourceApp> = self
            .apps()
            .await
            .values()
            .filter_map(|app| {
                let id = SourceAppId::parse(app.integration_key.as_str()).ok()?;
                Some(
                    SourceApp::new(
                        id,
                        [EndpointName::mcp(), EndpointName::api()],
                        app.icon.clone(),
                    )
                    .named(Some(app.name.clone())),
                )
            })
            .collect();
        apps.sort_by(|left, right| left.id.cmp(&right.id));
        apps
    }

    /// The slugs a connection made under integration `key` may be stored
    /// under: the key itself, the app id its name reads as, and the app
    /// Nango's integrations name it (through the cache; Nango unreadable
    /// leaves the first two). Rows store the app id a connect was made for;
    /// the catalog speaks integration keys.
    pub async fn slugs_of(&self, key: &SourceAppId) -> Vec<String> {
        let mut slugs = vec![key.as_str().to_owned()];
        if let Some(app) = self.ids.app_for(key.as_str(), PROVIDER_APPS) {
            slugs.push(app.as_str().to_owned());
        }
        if let Some(app) = self.by_key(key).await {
            slugs.push(app.app.as_str().to_owned());
        }
        slugs.sort();
        slugs.dedup();
        slugs
    }
}
