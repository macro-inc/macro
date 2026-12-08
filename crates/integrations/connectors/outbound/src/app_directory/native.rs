//! The account-link app and rollout-gated connector catalog.

use connectors_core::discovery::{AppDirectory, AppTool, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use connectors_core::ports::MacroConnectEnabledFlagReader;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::HashMap;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// One app as Macro Connect's catalog lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConnectCatalogApp {
    /// The apps Macro addresses it as.
    pub(crate) ids: Vec<ConnectorId>,
    /// Its display name.
    pub(crate) name: String,
    /// What connecting it enables.
    pub(crate) description: Option<String>,
    /// Its icon.
    pub(crate) icon_url: Option<String>,
}

/// Macro Connect's catalog, as the app directory reads it.
///
/// `#[async_trait]` so the directory holds it as `Arc<dyn ConnectCatalog>`
/// whether or not the process has Connect.
#[async_trait::async_trait]
pub(crate) trait ConnectCatalog: Send + Sync {
    /// Every app Connect serves.
    async fn apps(&self) -> Result<Vec<ConnectCatalogApp>, Report>;
}

/// [`AppDirectory`] over the account link and connector catalog.
pub(crate) struct NativeAppDirectory<F> {
    macro_connect_enabled: F,
    connect: Option<Arc<dyn ConnectCatalog>>,
}

impl<F> NativeAppDirectory<F>
where
    F: MacroConnectEnabledFlagReader,
{
    /// The account link and, for users on the rollout, Connect's catalog.
    pub(crate) fn new(macro_connect_enabled: F, connect: Option<Arc<dyn ConnectCatalog>>) -> Self {
        Self {
            macro_connect_enabled,
            connect,
        }
    }

    /// Every app `user` can connect, by name.
    pub(crate) async fn apps(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<CatalogApp>, Report> {
        let github = CatalogApp {
            id: ConnectorId::github(),
            name: "GitHub".to_owned(),
            description: Some(
                "Code hosting and collaboration platform for repositories, issues and pull requests."
                    .to_owned(),
            ),
            icon_url: None,
            categories: vec!["Developer Tools".to_owned()],
        };
        let mut apps = HashMap::from([(github.id.clone(), github)]);

        for connect_app in self.connect_apps(user).await {
            for id in &connect_app.ids {
                // The account link owns GitHub even when Connect lists it.
                if *id == ConnectorId::github() {
                    continue;
                }
                apps.insert(
                    id.clone(),
                    CatalogApp {
                        id: id.clone(),
                        name: connect_app.name.clone(),
                        description: connect_app.description.clone(),
                        icon_url: connect_app.icon_url.clone(),
                        categories: Vec::new(),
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

    /// Connect's apps when `user` is on the rollout. Off, or when the flag
    /// or Connect's catalog cannot be read, none: as the rules answer such a
    /// user (rule 9), so the catalog never offers an app the rules would not
    /// connect through Connect.
    async fn connect_apps(&self, user: &MacroUserIdStr<'static>) -> Vec<ConnectCatalogApp> {
        let Some(connect) = &self.connect else {
            return Vec::new();
        };
        match self.macro_connect_enabled.read(user).await {
            Ok(true) => {}
            Ok(false) => return Vec::new(),
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the Connect rollout flag; listing no Connect apps");
                return Vec::new();
            }
        }

        connect
            .apps()
            .await
            .inspect_err(|error| tracing::warn!(error = ?error, "could not read Connect's catalog; listing no Connect apps"))
            .unwrap_or_default()
    }
}

/// One page of `apps` matching `search`, from the offset `cursor` holds.
pub(crate) fn page(
    apps: Vec<CatalogApp>,
    search: Option<&str>,
    cursor: Option<&str>,
    limit: u32,
) -> Result<CatalogPage, Report> {
    let offset = match cursor {
        Some(cursor) => cursor
            .parse::<usize>()
            .map_err(|_| rootcause::report!("not a catalog cursor"))?,
        None => 0,
    };
    let search = search.map(str::to_lowercase);
    let matching: Vec<CatalogApp> = apps
        .into_iter()
        .filter(|app| {
            search.as_deref().is_none_or(|search| {
                app.name.to_lowercase().contains(search) || app.id.as_str().contains(search)
            })
        })
        .collect();

    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let end = offset.saturating_add(limit);
    let next_cursor = (end < matching.len()).then(|| end.to_string());
    let apps = matching.into_iter().skip(offset).take(limit).collect();

    Ok(CatalogPage { apps, next_cursor })
}

#[async_trait::async_trait]
impl<F> AppDirectory for NativeAppDirectory<F>
where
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
        Ok(self
            .apps(user)
            .await?
            .into_iter()
            .find(|entry| entry.id == *app))
    }

    /// Tool discovery happens through a connected session.
    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }
}
