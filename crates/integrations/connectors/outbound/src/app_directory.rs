//! The catalog's directories: the apps users browse, and the actions each
//! advertises before it is connected. [`native`] serves the apps a native
//! source connects, [`HostedAppDirectory`] the hosted app directory, and
//! [`merged`] both, the native entry winning for every app it serves.

use crate::pipedream::models::{CatalogEntry, CatalogPage as DirectoryPage};
use crate::reported;
use connectors_core::discovery::{AppDirectory, AppTool, Availability, CatalogApp, CatalogPage};
use connectors_core::models::{ConnectorId, Provider};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::HashSet;
use std::sync::Arc;

/// The catalog of a user on the ConnectV2 rollout, and the per-user pick.
pub(crate) mod connector;
pub(crate) mod merged;
pub(crate) mod native;
pub(crate) mod offline;
pub(crate) mod switched;
#[cfg(test)]
mod test;

/// Port for browsing the hosted directory of connectable apps.
pub(crate) trait ConnectorDirectory: Send + Sync + 'static {
    /// Search the directory.
    ///
    /// `search` filters apps by name; `None` browses everything. `cursor` is
    /// the opaque pagination cursor from a previous page. Implementations
    /// return entries most-popular-first, and only apps that can actually be
    /// connected and used (i.e. apps with an auth flow and at least one
    /// action to expose as a tool) and that the catalog doesn't hide.
    fn search(
        &self,
        user_id: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> impl Future<Output = anyhow::Result<DirectoryPage>> + Send;

    /// Look up one app by its name slug.
    ///
    /// `Ok(None)` when Pipedream has no connectable app under that exact slug:
    /// unknown, an app with no auth flow (nothing to connect), or one the
    /// catalog hides. A lookup that cannot be completed is an error, not a
    /// miss.
    fn retrieve(
        &self,
        user_id: &MacroUserIdStr<'static>,
        app_slug: &str,
    ) -> impl Future<Output = anyhow::Result<Option<CatalogEntry>>> + Send;
}

/// Read an app's advertised capabilities without invoking any of its tools.
pub(crate) trait ConnectorCapabilities: Send + Sync + 'static {
    /// List tools, including for apps this user has not connected yet.
    fn tools(
        &self,
        user_id: &MacroUserIdStr<'static>,
        app_slug: &str,
    ) -> impl Future<Output = anyhow::Result<Vec<connectors_core::discovery::AppTool>>> + Send;
}

/// [`AppDirectory`] over a hosted directory and its capability listing.
pub(crate) struct HostedAppDirectory<D> {
    directory: Arc<D>,
}

impl<D> HostedAppDirectory<D> {
    /// The catalog's directory over `directory`.
    pub(crate) fn new(directory: Arc<D>) -> Self {
        Self { directory }
    }
}

/// The entry as a catalog app, or `None` for a slug that names no app.
fn catalog_app(entry: CatalogEntry) -> Option<CatalogApp> {
    let id = ConnectorId::parse(&entry.app_slug)
        .inspect_err(|error| tracing::warn!(error = ?error, "skipping a directory entry whose slug is not an app"))
        .ok()?;

    Some(CatalogApp {
        id,
        name: entry.display_name,
        description: entry.description,
        icon_url: entry.icon_url,
        categories: entry.categories,
        products: Vec::new(),
        surfaces: None,
        availability: Availability::Available,
        provider: Provider::Pipedream,
    })
}

#[async_trait::async_trait]
impl<D> AppDirectory for HostedAppDirectory<D>
where
    D: ConnectorDirectory + ConnectorCapabilities,
{
    async fn search(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        let page = self
            .directory
            .search(user, search, cursor, limit)
            .await
            .map_err(reported)?;

        // An alias folds into the app it names (rule 4), so the page lists
        // that app once.
        let mut seen = HashSet::new();
        let apps = page
            .entries
            .into_iter()
            .filter_map(catalog_app)
            .filter(|app| seen.insert(app.id.clone()))
            .collect();

        Ok(CatalogPage {
            apps,
            next_cursor: page.next_cursor,
            incomplete: false,
        })
    }

    async fn retrieve(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        let entry = self
            .directory
            .retrieve(user, app.as_str())
            .await
            .map_err(reported)?;

        Ok(entry.and_then(catalog_app))
    }

    async fn tools(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        self.directory
            .tools(user, app.as_str())
            .await
            .map_err(reported)
    }
}

/// A directory with no apps, for tests of routes that need none.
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
