//! Connect's catalog as apps the native catalog lists.

use crate::app_directory::native::{ConnectCatalog, ConnectCatalogApp};
use crate::macro_connect::source::macro_slugs;
use crate::macro_connect::vendor::ConnectVendor;
use connectors_core::models::ConnectorId;
use rootcause::Report;
use std::sync::Arc;

/// [`ConnectCatalog`] over Connect's cached catalog.
pub(crate) struct ConnectAppCatalog {
    vendor: Arc<dyn ConnectVendor>,
}

impl ConnectAppCatalog {
    /// The catalog `vendor` serves.
    pub(crate) fn new(vendor: Arc<dyn ConnectVendor>) -> Self {
        Self { vendor }
    }
}

#[async_trait::async_trait]
impl ConnectCatalog for ConnectAppCatalog {
    async fn apps(&self) -> Result<Vec<ConnectCatalogApp>, Report> {
        let catalog = self.vendor.catalog().await?;

        Ok(catalog
            .iter()
            .map(|entry| ConnectCatalogApp {
                // A slug that names no app is left out, not allowed to hide
                // the entry's other slugs.
                ids: macro_slugs(entry)
                    .iter()
                    .filter_map(|slug| ConnectorId::parse(slug).ok())
                    .collect(),
                replaces_hosted: !entry.pipedream_app_slugs.is_empty(),
                name: entry.name.clone(),
                description: Some(entry.description.clone())
                    .filter(|description| !description.trim().is_empty()),
                icon_url: entry.icon_url.clone(),
            })
            .collect())
    }
}
