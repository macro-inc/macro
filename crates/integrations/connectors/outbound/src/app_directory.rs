//! The catalog's directory: the apps users browse, and the actions each
//! advertises before it is connected. [`ServiceAppDirectory`] lists the
//! overlaid apps and GitHub, always, and the connector service's catalog
//! (`GET /providers`) where the process has the service; [`NoAppDirectory`]
//! lists nothing, for fakes.

use crate::connector_service::apps::{self, ProviderCatalog};
use connector_core::model::Provider;
use connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use connectors_core::ports::{ConnectorServiceFlagReader, OverlayCatalog};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod names;
#[cfg(test)]
mod test;

/// A directory with no apps, for fakes.
#[cfg(any(test, feature = "test-fakes"))]
pub(crate) struct NoAppDirectory;

#[cfg(any(test, feature = "test-fakes"))]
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

/// The directory, one entry per app.
///
/// Overlaid apps (their vendor's own MCP server, connected natively) and
/// GitHub (the account link) are always offered, whatever the service
/// lists: named from a curated map or their slug, pictured by their
/// server's favicon. The connector service's apps are offered to users on
/// its rollout. Where the service lists an offered app, its entry wins (an
/// icon it lacks is filled from the overlay's). Apps sharing one overlay
/// server are browsed as one (the one the service lists, else the first
/// slug), but each can still be retrieved.
pub(crate) struct ServiceAppDirectory<F, O> {
    catalog: Option<Arc<ProviderCatalog>>,
    flag: F,
    overlays: O,
}

/// Every app a user may retrieve, and the ones a search lists.
struct Offered {
    apps: Vec<CatalogApp>,
    browsed: Vec<CatalogApp>,
}

impl<F: ConnectorServiceFlagReader, O: OverlayCatalog> ServiceAppDirectory<F, O> {
    /// The directory over the service's `catalog`, offered per `flag`, with
    /// `overlays` always offered.
    pub(crate) fn new(catalog: Arc<ProviderCatalog>, flag: F, overlays: O) -> Self {
        Self {
            catalog: Some(catalog),
            flag,
            overlays,
        }
    }

    /// The directory of a process without the connector service: the
    /// overlaid apps and GitHub.
    pub(crate) fn without_service(flag: F, overlays: O) -> Self {
        Self {
            catalog: None,
            flag,
            overlays,
        }
    }

    /// The service's entries this user is offered: every one on the
    /// rollout, else only those for `always` apps. None when the process has
    /// no service, or its catalog can't be read (the overlays still show).
    async fn service_entries(
        &self,
        user: &MacroUserIdStr<'static>,
        always: &BTreeMap<ConnectorId, CatalogApp>,
    ) -> Vec<CatalogApp> {
        let Some(catalog) = &self.catalog else {
            return Vec::new();
        };
        let providers = match catalog.providers().await {
            Ok(providers) => providers,
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the connector service's catalog; offering the overlaid apps alone");
                return Vec::new();
            }
        };
        let on = self.flag.read(user).await.unwrap_or_else(|error| {
            tracing::warn!(error = ?error, "could not read the connector service rollout flag; counting it as off");
            false
        });
        entries(&providers)
            .into_iter()
            .filter(|app| on || always.contains_key(&app.id))
            .collect()
    }

    /// Every app the user is offered, by name.
    async fn offered(&self, user: &MacroUserIdStr<'static>) -> Result<Offered, Report> {
        let overlays = self.overlays.overlays().await?;
        let mut apps: BTreeMap<ConnectorId, CatalogApp> = overlays
            .iter()
            .map(|(app, server)| (app.clone(), names::overlay_entry(app, server.as_str())))
            .collect();
        apps.entry(ConnectorId::github())
            .or_insert_with(|| names::overlay_entry(&ConnectorId::github(), ""));

        let listed = self.service_entries(user, &apps).await;
        let listed_ids: BTreeSet<ConnectorId> = listed.iter().map(|app| app.id.clone()).collect();
        for mut entry in listed {
            if entry.icon_url.is_none() {
                entry.icon_url = apps.get(&entry.id).and_then(|own| own.icon_url.clone());
            }
            apps.insert(entry.id.clone(), entry);
        }

        // One browsed entry per overlay server: the app the service lists
        // there, else the first slug.
        let mut hidden = BTreeSet::new();
        let mut servers: BTreeMap<&str, Vec<&ConnectorId>> = BTreeMap::new();
        for (app, server) in overlays.iter() {
            servers.entry(server.as_str()).or_default().push(app);
        }
        for mut at_server in servers.into_values() {
            at_server.sort();
            let shown = at_server
                .iter()
                .find(|app| listed_ids.contains(**app))
                .or_else(|| at_server.first())
                .copied();
            hidden.extend(
                at_server
                    .into_iter()
                    .filter(|app| Some(*app) != shown)
                    .cloned(),
            );
        }

        let apps = sorted(apps.into_values().collect());
        let browsed = apps
            .iter()
            .filter(|app| !hidden.contains(&app.id))
            .cloned()
            .collect();
        Ok(Offered { apps, browsed })
    }
}

/// `apps` by name, ties by slug.
fn sorted(mut apps: Vec<CatalogApp>) -> Vec<CatalogApp> {
    apps.sort_by(|left, right| {
        (left.name.to_lowercase(), left.id.as_str())
            .cmp(&(right.name.to_lowercase(), right.id.as_str()))
    });
    apps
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
        let Some(connect) = apps::connect_provider(&app, providers, None) else {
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
    sorted(by_app.into_values().collect())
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
            .browsed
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
            .apps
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
