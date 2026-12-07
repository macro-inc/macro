//! The catalog while the hosted directory is down or switched off: the
//! native catalog, then every app from the stored snapshot of the hosted
//! directory that no native source serves, listed as temporarily
//! unavailable. Nothing here calls the hosted directory.
//!
//! The snapshot (`pipedream_apps.json`) lists the apps Pipedream's
//! directory offered that have actions to expose. Pipedream's API was down
//! when it was taken, so its names come from Pipedream's public components
//! repository, its copy and categories were written for each app, and its
//! icons are the vendor's own where one could be found.

use crate::app_directory::native::{NativeAppDirectory, ShippedMetadata, page};
use connectors_core::discovery::{AppDirectory, AppTool, Availability, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use connectors_core::ports::{MacroConnectEnabledFlagReader, OverlayCatalog};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// [`AppDirectory`] over the native catalog and the hosted directory's
/// snapshot.
pub(crate) struct OfflineAppDirectory<O, F> {
    native: Arc<NativeAppDirectory<O, F>>,
    /// The snapshot's apps, by name, every one temporarily unavailable.
    snapshot: Vec<CatalogApp>,
}

impl<O, F> OfflineAppDirectory<O, F>
where
    O: OverlayCatalog,
    F: MacroConnectEnabledFlagReader,
{
    /// The native catalog, followed by `snapshot`'s apps.
    pub(crate) fn new(native: Arc<NativeAppDirectory<O, F>>, snapshot: &ShippedMetadata) -> Self {
        let mut snapshot: Vec<CatalogApp> = snapshot
            .apps()
            .cloned()
            .map(|app| CatalogApp {
                availability: Availability::TemporarilyUnavailable,
                ..app
            })
            .collect();
        snapshot.sort_by(|left, right| {
            (left.name.to_lowercase(), &left.id).cmp(&(right.name.to_lowercase(), &right.id))
        });

        Self { native, snapshot }
    }

    /// Every app, connectable ones first: the native catalog, then the
    /// snapshot's apps it does not serve.
    async fn apps(&self, user: &MacroUserIdStr<'static>) -> Result<Vec<CatalogApp>, Report> {
        let mut apps: Vec<CatalogApp> = self
            .native
            .apps(user)
            .await?
            .into_iter()
            .map(|native| native.app)
            .collect();
        let served: HashSet<ConnectorId> = apps.iter().map(|app| app.id.clone()).collect();
        apps.extend(
            self.snapshot
                .iter()
                .filter(|app| !served.contains(&app.id))
                .cloned(),
        );

        Ok(apps)
    }
}

#[async_trait::async_trait]
impl<O, F> AppDirectory for OfflineAppDirectory<O, F>
where
    O: OverlayCatalog,
    F: MacroConnectEnabledFlagReader,
{
    async fn search(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        page(self.apps(user).await?, search, cursor, limit)
    }

    async fn retrieve(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        if let Some(native) = self.native.retrieve(user, app).await? {
            return Ok(Some(native));
        }
        Ok(self.snapshot.iter().find(|entry| entry.id == *app).cloned())
    }

    /// None: a native app lists its tools only once connected, and an
    /// unavailable one cannot be asked.
    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }

    async fn unavailable(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<BTreeSet<ConnectorId>, Report> {
        Ok(self
            .apps(user)
            .await?
            .into_iter()
            .filter(|app| !app.availability.is_available())
            .map(|app| app.id)
            .collect())
    }
}
