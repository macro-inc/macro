//! The catalog for a user on the ConnectV2 rollout (`connect-v2`): one entry
//! per connector provider (one OAuth client, one grant), every app Nango
//! serves that the connector doesn't list, and GitHub, Macro's own (the
//! account link). No Pipedream directory and no native overlays.
//!
//! [`FlaggedAppDirectory`] picks per user: the flag off (or unreadable, or a
//! process without the connector) answers exactly as the catalog did before
//! the flag; on, [`ConnectorAppDirectory`] answers.

use super::native::{NativeApp, ShippedMetadata, page};
use connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use connectors_core::ports::ConnectV2FlagReader;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::HashMap;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// One app as the connector's catalog lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConnectorCatalogApp {
    /// The apps Macro addresses it as.
    pub(crate) ids: Vec<ConnectorId>,
    /// Its display name.
    pub(crate) name: String,
    /// What connecting it enables.
    pub(crate) description: Option<String>,
    /// Its icon.
    pub(crate) icon_url: Option<String>,
}

/// The connector's catalog, as the directory reads it.
///
/// `#[async_trait]` so the directory holds it as `Arc<dyn ConnectorAppCatalog>`.
#[async_trait::async_trait]
pub(crate) trait ConnectorAppCatalog: Send + Sync {
    /// Every app the connector serves.
    async fn apps(&self) -> Result<Vec<ConnectorCatalogApp>, Report>;
}

/// [`AppDirectory`] over the connector's catalog, Nango's allowlist and
/// GitHub.
pub(crate) struct ConnectorAppDirectory {
    connector: Arc<dyn ConnectorAppCatalog>,
    shipped: Arc<ShippedMetadata>,
    nango: Vec<ConnectorId>,
}

impl ConnectorAppDirectory {
    /// The catalog over `connector`, with `nango` the apps Nango serves.
    pub(crate) fn new(
        connector: Arc<dyn ConnectorAppCatalog>,
        shipped: Arc<ShippedMetadata>,
        nango: Vec<ConnectorId>,
    ) -> Self {
        Self {
            connector,
            shipped,
            nango,
        }
    }

    /// GitHub, every app the connector serves and every app Nango serves,
    /// by name. The connector's name, description and icon win where it
    /// lists them; otherwise the shipped ones stay (it lists no categories
    /// at all). An app only Nango serves is listed from the shipped
    /// metadata. The entry names an app, never which source counts for it.
    async fn apps(&self) -> Result<Vec<NativeApp>, Report> {
        let github = ConnectorId::github();
        let mut apps: HashMap<ConnectorId, NativeApp> = HashMap::from([(
            github.clone(),
            NativeApp {
                app: self.shipped.app(&github),
                hosted_lists_it: false,
            },
        )]);
        for app in &self.nango {
            apps.insert(
                app.clone(),
                NativeApp {
                    app: self.shipped.app(app),
                    hosted_lists_it: false,
                },
            );
        }

        for connector_app in self.connector.apps().await? {
            for id in &connector_app.ids {
                // GitHub is Macro's own: the account link, never the
                // connector's.
                if *id == github {
                    continue;
                }
                let shipped = shipped_match(&self.shipped, id);
                let categories = shipped
                    .map(|shipped| shipped.categories.clone())
                    .unwrap_or_default();
                let description = connector_app
                    .description
                    .clone()
                    .or_else(|| shipped.and_then(|shipped| shipped.description.clone()));
                let icon_url = connector_app
                    .icon_url
                    .clone()
                    .or_else(|| shipped.and_then(|shipped| shipped.icon_url.clone()));
                apps.insert(
                    id.clone(),
                    NativeApp {
                        app: CatalogApp {
                            id: id.clone(),
                            name: connector_app.name.clone(),
                            description,
                            icon_url,
                            categories,
                        },
                        hosted_lists_it: false,
                    },
                );
            }
        }

        let mut apps: Vec<NativeApp> = apps.into_values().collect();
        apps.sort_by(|left, right| {
            (left.app.name.to_lowercase(), &left.app.id)
                .cmp(&(right.app.name.to_lowercase(), &right.app.id))
        });
        Ok(apps)
    }
}

/// Macro's shipped metadata for a provider, where one entry clearly is it:
/// its id, read as a slug (`-` as `_`), with or without an `-mcp` suffix.
/// Anything else keeps the provider's own name and icon only.
fn shipped_match<'a>(shipped: &'a ShippedMetadata, id: &ConnectorId) -> Option<&'a CatalogApp> {
    let slug = id.as_str();
    let plain = slug.strip_suffix("-mcp").unwrap_or(slug).replace('-', "_");
    shipped.get(id).or_else(|| {
        ConnectorId::parse(&plain)
            .ok()
            .and_then(|plain| shipped.get(&plain))
    })
}

#[async_trait::async_trait]
impl AppDirectory for ConnectorAppDirectory {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        page(self.apps().await?, search, cursor, limit)
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        Ok(self
            .apps()
            .await?
            .into_iter()
            .find(|listed| listed.app.id == *app)
            .map(|listed| listed.app))
    }

    /// None: the connector's apps list their tools only through a grant, so
    /// nothing is advertised before connecting.
    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }
}

/// The catalog each user sees under their `connect-v2` flag: `off` with it
/// off, unreadable, or without the connector; `on` with it on.
pub(crate) struct FlaggedAppDirectory<F> {
    flag: F,
    off: Arc<dyn AppDirectory>,
    on: Option<Arc<dyn AppDirectory>>,
}

impl<F: ConnectV2FlagReader> FlaggedAppDirectory<F> {
    pub(crate) fn new(
        flag: F,
        off: Arc<dyn AppDirectory>,
        on: Option<Arc<dyn AppDirectory>>,
    ) -> Self {
        Self { flag, off, on }
    }

    async fn directory(&self, user: &MacroUserIdStr<'static>) -> &Arc<dyn AppDirectory> {
        let Some(on) = &self.on else {
            return &self.off;
        };
        match self.flag.read(user).await {
            Ok(true) => on,
            Ok(false) => &self.off,
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the ConnectV2 rollout flag; listing the catalog as if it were off");
                &self.off
            }
        }
    }
}

#[async_trait::async_trait]
impl<F: ConnectV2FlagReader> AppDirectory for FlaggedAppDirectory<F> {
    async fn search(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        self.directory(user)
            .await
            .search(user, search, cursor, limit)
            .await
    }

    async fn retrieve(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        self.directory(user).await.retrieve(user, app).await
    }

    async fn tools(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        self.directory(user).await.tools(user, app).await
    }
}
