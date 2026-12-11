//! The apps Composio serves: the toolkits of the project's enabled auth
//! configs, read from Composio through a short per-process cache. Creating an
//! auth config in Composio's dashboard turns its app on; deleting or
//! disabling it turns the app off within [`APPS_TTL`](integrations_outbound::hosted_apps::APPS_TTL).
//!
//! A toolkit's slug is not always Macro's app id (`googledrive` is
//! `google_drive`): [`TOOLKIT_APPS`] and [`MacroAppIds`] name it. Composio
//! is still called by the toolkit's own slug.
//!
//! Which source serves an app is the catalog rows' call, not this list's:
//! it is Composio's own catalog (the source's `apps()`), by toolkit slug,
//! which only checks that a row's toolkit has an enabled auth config.
//!
//! A read that fails or takes longer than [`APPS_READ_TIMEOUT`](integrations_outbound::hosted_apps::APPS_READ_TIMEOUT) is no apps
//! for [`APPS_RETRY_AFTER`](integrations_outbound::hosted_apps::APPS_RETRY_AFTER) ([`AppsCache`]).

use crate::models::{AuthConfig, ComposioApp, TOOLKIT_APPS};
use crate::source::ComposioVendor;
use integrations_core::models::ConnectorId;
use integrations_core::serving::{EndpointName, Icon, SourceApp, SourceAppId};
use integrations_outbound::app_metadata::ShippedMetadata;
use integrations_outbound::hosted_apps::{AppsCache, CacheRead, MacroAppIds, bounded};
use integrations_outbound::icons;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The apps Composio serves, by app.
pub type ComposioAppMap = HashMap<ConnectorId, ComposioApp>;

/// The apps Composio serves, read from its auth configs and cached.
pub struct ComposioAppCatalog {
    vendor: Arc<dyn ComposioVendor>,
    ids: Arc<MacroAppIds>,
    shipped: Arc<ShippedMetadata>,
    cache: AppsCache<ComposioAppMap>,
}

impl ComposioAppCatalog {
    /// The apps of `vendor`'s auth configs, named by `ids` and from
    /// `shipped`.
    pub fn new(
        vendor: Arc<dyn ComposioVendor>,
        ids: Arc<MacroAppIds>,
        shipped: Arc<ShippedMetadata>,
    ) -> Self {
        Self {
            vendor,
            ids,
            shipped,
            cache: AppsCache::default(),
        }
    }

    /// The apps Composio serves now: cached for [`APPS_TTL`](integrations_outbound::hosted_apps::APPS_TTL). Composio
    /// unreadable is no apps, logged and kept for [`APPS_RETRY_AFTER`](integrations_outbound::hosted_apps::APPS_RETRY_AFTER).
    #[tracing::instrument(name = "composio.apps", skip_all, fields(cached = tracing::field::Empty, read_failed = tracing::field::Empty, apps = tracing::field::Empty))]
    pub async fn apps(&self) -> Arc<ComposioAppMap> {
        let (apps, outcome) = self
            .cache
            .get(async {
                let configs = bounded("composio.auth_configs", self.vendor.auth_configs()).await;
                Some(self.build(configs?))
            })
            .await;
        let span = tracing::Span::current();
        span.record("cached", outcome == CacheRead::Cached);
        span.record("read_failed", outcome == CacheRead::Failed);
        span.record("apps", apps.len());
        apps
    }

    /// The app toolkit `toolkit` is for, if Composio has an enabled auth
    /// config for it now.
    pub async fn by_toolkit(&self, toolkit: &SourceAppId) -> Option<ComposioApp> {
        self.apps()
            .await
            .values()
            .find(|app| app.toolkit.as_str() == toolkit.as_str())
            .cloned()
    }

    /// One app per toolkit with an enabled auth config, keeping the first
    /// config by id where a toolkit has several (and the first toolkit where
    /// two name one app).
    fn build(&self, configs: Vec<AuthConfig>) -> ComposioAppMap {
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
            let shipped = self.shipped.app(&app);
            let name = shipped.name;
            // The app's own icon: Macro's shipped one, else the toolkit's
            // logo from Composio (which can be Composio's own wordmark tile).
            let shipped_icon = shipped
                .icon_url
                .as_deref()
                .filter(|url| Icon::parse(url).is_ok());
            let icon = icons::vendor_or_monogram(shipped_icon.or(config.logo.as_deref()), &name);
            apps.insert(
                app.clone(),
                ComposioApp {
                    app,
                    auth_config_id: config.id,
                    toolkit: config.toolkit,
                    name,
                    icon,
                },
            );
        }
        apps
    }
}

impl ComposioAppCatalog {
    /// Composio's own catalog: its toolkits with an enabled auth config,
    /// each with MCP tools and its REST API (Composio's proxy).
    pub async fn source_apps(&self) -> Vec<SourceApp> {
        let mut apps: Vec<SourceApp> = self
            .apps()
            .await
            .values()
            .filter_map(|app| {
                let id = SourceAppId::parse(app.toolkit.as_str()).ok()?;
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

    /// The slugs a connection to `toolkit` may be stored under: the toolkit
    /// itself, the app id it reads as ([`TOOLKIT_APPS`], [`MacroAppIds`]),
    /// and the app Composio's auth configs name it (through the cache;
    /// Composio unreadable leaves the first two). Rows store the app id a
    /// connect was made for; the catalog speaks toolkits.
    pub async fn slugs_of(&self, toolkit: &SourceAppId) -> Vec<String> {
        let mut slugs = vec![toolkit.as_str().to_owned()];
        if let Some(app) = self.ids.app_for(toolkit.as_str(), TOOLKIT_APPS) {
            slugs.push(app.as_str().to_owned());
        }
        if let Some(app) = self.by_toolkit(toolkit).await {
            slugs.push(app.app.as_str().to_owned());
        }
        slugs.sort();
        slugs.dedup();
        slugs
    }
}

/// The toolkit a row stored under `slug` was made for when no enabled auth
/// config says: the [`TOOLKIT_APPS`] toolkit of that app id, else the slug.
pub fn toolkit_of_slug(slug: &str) -> Option<SourceAppId> {
    let toolkit = TOOLKIT_APPS
        .iter()
        .find(|(_, app)| *app == slug)
        .map_or(slug, |(toolkit, _)| toolkit);
    SourceAppId::parse(toolkit).ok()
}
