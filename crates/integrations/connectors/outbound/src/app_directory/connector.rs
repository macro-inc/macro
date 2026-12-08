//! The catalog: one entry per connector provider (one OAuth client, one
//! grant), and GitHub, Macro's own (the account link). A process without the
//! connector lists GitHub alone.

use super::native::{ShippedMetadata, page};
use connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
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

/// [`AppDirectory`] over the connector's catalog and GitHub.
pub(crate) struct ConnectorAppDirectory {
    /// `None` in a process that is not the connector's client.
    connector: Option<Arc<dyn ConnectorAppCatalog>>,
    shipped: Arc<ShippedMetadata>,
}

impl ConnectorAppDirectory {
    pub(crate) fn new(
        connector: Option<Arc<dyn ConnectorAppCatalog>>,
        shipped: Arc<ShippedMetadata>,
    ) -> Self {
        Self { connector, shipped }
    }

    /// GitHub and every app the connector serves, by name. The connector's
    /// name, description and icon win where it lists them; otherwise the
    /// shipped ones stay (it lists no categories at all).
    async fn apps(&self) -> Result<Vec<CatalogApp>, Report> {
        let github = ConnectorId::github();
        let mut apps: HashMap<ConnectorId, CatalogApp> =
            HashMap::from([(github.clone(), self.shipped.app(&github))]);

        let listed = match &self.connector {
            Some(connector) => connector.apps().await?,
            None => Vec::new(),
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
                    CatalogApp {
                        id: id.clone(),
                        name: connector_app.name.clone(),
                        description,
                        icon_url,
                        categories,
                    },
                );
            }
        }

        let mut apps: Vec<CatalogApp> = apps.into_values().collect();
        apps.sort_by(|left, right| {
            (left.name.to_lowercase(), &left.id).cmp(&(right.name.to_lowercase(), &right.id))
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
            .find(|listed| listed.id == *app))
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
