//! The catalog's directory: the apps users browse, and the actions each
//! advertises before it is connected. [`ServiceAppDirectory`] lists the
//! connector service's catalog (`GET /providers`); a process without the
//! service has none ([`NoAppDirectory`]).

use crate::connector_service::apps::{self, ProviderCatalog};
use connector_core::model::Provider;
use connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use connectors_core::ports::{ConnectorServiceFlagReader, OverlayCatalog};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::BTreeMap;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The directory of a process without a hosted catalog: no apps.
pub(crate) struct NoAppDirectory;

#[async_trait::async_trait]
impl AppDirectory for NoAppDirectory {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        _search: Option<&str>,
        _cursor: Option<&str>,
        _limit: u32,
    ) -> Result<CatalogPage, Report> {
        Ok(CatalogPage::default())
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        Ok(None)
    }

    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }
}

/// The connector service's catalog as the directory, one entry per app.
///
/// A user without the `connector-service` rollout is offered only the apps
/// they can connect without the service: overlaid apps (their vendor's own
/// MCP server) and GitHub (the account link).
pub(crate) struct ServiceAppDirectory<F, O> {
    catalog: Arc<ProviderCatalog>,
    flag: F,
    overlays: O,
}

impl<F: ConnectorServiceFlagReader, O: OverlayCatalog> ServiceAppDirectory<F, O> {
    /// The directory over `catalog`, offered per `flag`, with `overlays`
    /// saying what is connectable without the service.
    pub(crate) fn new(catalog: Arc<ProviderCatalog>, flag: F, overlays: O) -> Self {
        Self {
            catalog,
            flag,
            overlays,
        }
    }

    /// Every app the user is offered, by name.
    async fn offered(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<CatalogApp>, Report> {
        let providers = self.catalog.providers().await?;
        let mut apps = entries(&providers);
        let on = self.flag.read(user).await.unwrap_or_else(|error| {
            tracing::warn!(error = ?error, "could not read the connector service rollout flag; counting it as off");
            false
        });
        if !on {
            let overlays = self.overlays.overlays().await?;
            apps.retain(|app| overlays.is_overlaid(&app.id) || app.id == ConnectorId::github());
        }
        Ok(apps)
    }
}

/// One entry per app the catalog's providers serve, named and pictured by
/// the provider a user connects it through, sorted by name.
pub(crate) fn entries(providers: &[Provider]) -> Vec<CatalogApp> {
    let mut by_app: BTreeMap<ConnectorId, CatalogApp> = BTreeMap::new();
    for provider in providers {
        let Some(app) = apps::app_of(&provider.id) else {
            continue;
        };
        if by_app.contains_key(&app) {
            continue;
        }
        let Some(connect) = apps::connect_provider(&app, providers) else {
            continue;
        };
        let Some(shown) = providers.iter().find(|listed| listed.id == connect) else {
            continue;
        };
        by_app.insert(
            app.clone(),
            CatalogApp {
                id: app,
                name: shown.name.clone(),
                description: None,
                icon_url: shown.icon_url.as_ref().map(ToString::to_string),
                categories: Vec::new(),
            },
        );
    }
    let mut apps: Vec<CatalogApp> = by_app.into_values().collect();
    apps.sort_by(|left, right| {
        (left.name.to_lowercase(), left.id.as_str())
            .cmp(&(right.name.to_lowercase(), right.id.as_str()))
    });
    apps
}

#[async_trait::async_trait]
impl<F, O> AppDirectory for ServiceAppDirectory<F, O>
where
    F: ConnectorServiceFlagReader,
    O: OverlayCatalog,
{
    /// Apps whose name or slug contains `search`, by name, paged by offset.
    async fn search(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        let search = search.map(str::to_lowercase);
        let matching: Vec<CatalogApp> = self
            .offered(user)
            .await?
            .into_iter()
            .filter(|app| {
                search.as_ref().is_none_or(|search| {
                    app.name.to_lowercase().contains(search) || app.id.as_str().contains(search)
                })
            })
            .collect();
        let start: usize = match cursor {
            Some(cursor) => cursor
                .parse()
                .map_err(|_| rootcause::report!("the catalog cursor is not an offset"))?,
            None => 0,
        };
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let end = start.saturating_add(limit).min(matching.len());
        let apps = matching
            .get(start..end)
            .map(<[CatalogApp]>::to_vec)
            .unwrap_or_default();
        Ok(CatalogPage {
            next_cursor: (end < matching.len()).then(|| end.to_string()),
            apps,
        })
    }

    async fn retrieve(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        Ok(self
            .offered(user)
            .await?
            .into_iter()
            .find(|entry| entry.id == *app))
    }

    /// The service lists no tools before a connection is made.
    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }
}
