//! The catalog for a user on the ConnectV2 rollout (`connect-v2`): one entry
//! per connector provider (one OAuth client, one grant), every app Nango or
//! Composio serves that the connector doesn't list, and GitHub, Macro's own (the
//! account link). No Pipedream directory and no native overlays.
//!
//! [`FlaggedAppDirectory`] picks per user: the flag off (or unreadable, or a
//! process without the connector) answers exactly as the catalog did before
//! the flag; on, [`ConnectorAppDirectory`] answers, listing Nango's apps only
//! for a user on the `nango` flag too, and Composio's only for one on
//! `composio`.

use super::native::{NativeApp, ShippedMetadata, page};
use crate::composio::apps::ComposioAppCatalog;
use connectors_core::discovery::{AppDirectory, AppTool, Availability, CatalogApp, CatalogPage};
use connectors_core::models::{ConnectorId, Surfaces};
use connectors_core::ports::RolloutFlagReader;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::{BTreeSet, HashMap};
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
    /// What a grant through it provides: MCP where it lists an MCP server,
    /// the API where it lists the REST API.
    pub(crate) surfaces: Surfaces,
}

/// The connector's catalog, as the directory reads it.
///
/// `#[async_trait]` so the directory holds it as `Arc<dyn ConnectorAppCatalog>`.
#[async_trait::async_trait]
pub(crate) trait ConnectorAppCatalog: Send + Sync {
    /// Every app the connector serves.
    async fn apps(&self) -> Result<Vec<ConnectorCatalogApp>, Report>;
}

/// [`AppDirectory`] over the connector's catalog, the hosted sources'
/// allowlists (Nango's, Composio's) and GitHub.
pub(crate) struct ConnectorAppDirectory {
    connector: Arc<dyn ConnectorAppCatalog>,
    shipped: Arc<ShippedMetadata>,
    nango: Vec<ConnectorId>,
    composio: Option<Arc<ComposioAppCatalog>>,
}

impl ConnectorAppDirectory {
    /// The catalog over `connector`, with `nango` the apps the hosted
    /// sources (Nango, Composio) serve to the user.
    pub(crate) fn new(
        connector: Arc<dyn ConnectorAppCatalog>,
        shipped: Arc<ShippedMetadata>,
        nango: Vec<ConnectorId>,
    ) -> Self {
        Self {
            connector,
            shipped,
            nango,
            composio: None,
        }
    }

    /// The same, listing the apps Composio serves too, read from its auth
    /// configs at each ask.
    #[must_use]
    pub(crate) fn with_composio(mut self, composio: Arc<ComposioAppCatalog>) -> Self {
        self.composio = Some(composio);
        self
    }

    /// GitHub, every app the connector serves and every app Nango serves,
    /// by name, and whether the connector's apps are left out. The
    /// connector's name, description and icon win where it lists them;
    /// otherwise the shipped ones stay (it lists no categories at all). An
    /// app only Nango serves is listed from the shipped metadata. The entry
    /// names an app, never which source counts for it.
    ///
    /// When the connector's catalog can't be read (Macro's client login is
    /// refused, the connector answers 5xx or can't be reached), GitHub, which
    /// is Macro's own, and Nango's apps still list, and the answer says it is
    /// incomplete.
    #[tracing::instrument(
        name = "connectors.connector_catalog",
        skip_all,
        fields(
            apps = tracing::field::Empty,
            connector_catalog_down = tracing::field::Empty,
            connector_catalog_error = tracing::field::Empty,
        )
    )]
    async fn apps(&self) -> (Vec<NativeApp>, bool) {
        let github = ConnectorId::github();
        let mut apps: HashMap<ConnectorId, NativeApp> = HashMap::from([(
            github.clone(),
            NativeApp {
                app: self.shipped.app(&github),
                hosted_lists_it: false,
            },
        )]);
        let composio = match &self.composio {
            Some(composio) => composio.apps().await.keys().cloned().collect(),
            None => Vec::new(),
        };
        for app in self.nango.iter().chain(&composio) {
            apps.insert(
                app.clone(),
                NativeApp {
                    app: self.shipped.app(app),
                    hosted_lists_it: false,
                },
            );
        }

        let (listed, incomplete) = match self.connector.apps().await {
            Ok(listed) => (listed, false),
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the connector's catalog; listing Macro's own apps without it");
                tracing::Span::current()
                    .record("connector_catalog_down", true)
                    .record("connector_catalog_error", tracing::field::display(&error));
                (Vec::new(), true)
            }
        };

        for connector_app in listed {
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
                            surfaces: Some(connector_app.surfaces),
                            availability: Availability::Available,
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
        tracing::Span::current().record("apps", apps.len());
        (apps, incomplete)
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
        let (apps, incomplete) = self.apps().await;
        let apps = apps.into_iter().map(|native| native.app).collect();
        let mut page = page(apps, search, cursor, limit)?;
        page.incomplete = incomplete;
        Ok(page)
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        let (apps, incomplete) = self.apps().await;
        match apps.into_iter().find(|listed| listed.app.id == *app) {
            Some(listed) => Ok(Some(listed.app)),
            // Not knowing whether the connector serves it is not a miss.
            None if incomplete => Err(rootcause::report!(
                "the connector's catalog could not be read"
            )),
            None => Ok(None),
        }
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

/// The catalog each user sees under their rollout flags: `off` with
/// `connect-v2` off, unreadable, or without the connector; with it on, the
/// one of `on` listing the hosted sources the user is flagged for.
pub(crate) struct FlaggedAppDirectory<F> {
    flag: F,
    off: Arc<dyn AppDirectory>,
    on: Option<OnDirectories>,
}

/// The catalogs a user on `connect-v2` sees, with and without Nango's and
/// Composio's apps.
pub(crate) struct OnDirectories {
    /// The connector's apps and GitHub.
    pub(crate) connector: Arc<dyn AppDirectory>,
    /// The same, with Nango's apps.
    pub(crate) nango: Arc<dyn AppDirectory>,
    /// The same, with Composio's apps.
    pub(crate) composio: Arc<dyn AppDirectory>,
    /// The same, with Nango's and Composio's apps.
    pub(crate) nango_and_composio: Arc<dyn AppDirectory>,
}

impl<F: RolloutFlagReader> FlaggedAppDirectory<F> {
    pub(crate) fn new(flag: F, off: Arc<dyn AppDirectory>, on: Option<OnDirectories>) -> Self {
        Self { flag, off, on }
    }

    async fn directory(&self, user: &MacroUserIdStr<'static>) -> &Arc<dyn AppDirectory> {
        let Some(on) = &self.on else {
            return &self.off;
        };
        match self.flag.read(user).await {
            Ok(flags) if flags.connect_v2 => match (flags.nango, flags.composio) {
                (true, true) => &on.nango_and_composio,
                (true, false) => &on.nango,
                (false, true) => &on.composio,
                (false, false) => &on.connector,
            },
            Ok(_) => &self.off,
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the rollout flags; listing the catalog as if they were off");
                &self.off
            }
        }
    }
}

#[async_trait::async_trait]
impl<F: RolloutFlagReader> AppDirectory for FlaggedAppDirectory<F> {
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

    async fn unavailable(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<BTreeSet<ConnectorId>, Report> {
        self.directory(user).await.unavailable(user).await
    }
}
