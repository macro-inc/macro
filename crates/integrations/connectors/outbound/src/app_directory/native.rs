//! The catalog Macro serves without the hosted directory: the apps a user
//! can connect through a native source.
//!
//! That is every overlaid app (the vendor's own MCP server), GitHub (the
//! account link), and, for a user on the Macro Connect rollout, every app
//! Connect serves. Their names, descriptions, icons and categories come from
//! Connect's catalog where Connect serves the app, else from the metadata
//! shipped with this crate (`native_apps.json`).
//!
//! `native_apps.json` holds an entry for every overlaid app, keyed by slug
//! (a test checks the migrated overlay table against it). Its copy was
//! written from each vendor's MCP registry entry and home page, its icons
//! are the vendor's own, and its categories are the hosted directory's
//! vocabulary. Add an entry with every overlay a migration adds; an app
//! without one is listed under its slug, with no icon or description.

use connectors_core::discovery::{AppDirectory, AppTool, Availability, CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use connectors_core::ports::{MacroConnectEnabledFlagReader, OverlayCatalog};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The metadata shipped for native apps: one entry per app, keyed by slug.
const SHIPPED_APPS: &str = include_str!("native_apps.json");

/// The apps Pipedream's directory offered, stored for when it is down: one
/// entry per app, keyed by Pipedream slug.
const PIPEDREAM_SNAPSHOT: &str = include_str!("pipedream_apps.json");

/// One app as Macro Connect's catalog lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConnectCatalogApp {
    /// The apps Macro addresses it as.
    pub(crate) ids: Vec<ConnectorId>,
    /// Whether it replaces apps the hosted directory lists; `false` for an
    /// app only Connect serves.
    pub(crate) replaces_hosted: bool,
    /// Its display name.
    pub(crate) name: String,
    /// What connecting it enables.
    pub(crate) description: Option<String>,
    /// Its icon.
    pub(crate) icon_url: Option<String>,
}

/// Macro Connect's catalog, as the native catalog reads it.
///
/// `#[async_trait]` so the directory holds it as `Arc<dyn ConnectCatalog>`
/// whether or not the process has Connect.
#[async_trait::async_trait]
pub(crate) trait ConnectCatalog: Send + Sync {
    /// Every app Connect serves.
    async fn apps(&self) -> Result<Vec<ConnectCatalogApp>, Report>;
}

/// An app's shipped metadata, as `native_apps.json` spells it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShippedApp {
    name: String,
    description: Option<String>,
    icon_url: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
}

/// The metadata shipped for native apps, read once at startup.
#[derive(Clone, Debug, Default)]
pub(crate) struct ShippedMetadata {
    apps: HashMap<ConnectorId, CatalogApp>,
}

impl ShippedMetadata {
    /// The metadata shipped with this crate. Fails on a malformed file,
    /// which tests catch before it ships.
    pub(crate) fn load() -> Result<Self, Report> {
        Self::parse(SHIPPED_APPS)
    }

    /// The stored snapshot of Pipedream's directory, in the same shape.
    pub(crate) fn pipedream_snapshot() -> Result<Self, Report> {
        Self::parse(PIPEDREAM_SNAPSHOT)
    }

    pub(crate) fn parse(json: &str) -> Result<Self, Report> {
        let entries: BTreeMap<String, ShippedApp> =
            serde_json::from_str(json).map_err(Report::new)?;
        let apps = entries
            .into_iter()
            .map(|(slug, entry)| {
                let id = ConnectorId::parse(&slug).map_err(Report::new)?;
                let app = CatalogApp {
                    id: id.clone(),
                    name: entry.name,
                    description: entry.description,
                    icon_url: entry.icon_url,
                    categories: entry.categories,
                    availability: Availability::Available,
                };
                Ok::<_, Report>((id, app))
            })
            .collect::<Result<_, _>>()?;

        Ok(Self { apps })
    }

    /// Every app, in no particular order.
    pub(crate) fn apps(&self) -> impl Iterator<Item = &CatalogApp> {
        self.apps.values()
    }

    /// The metadata for `app`, if any was shipped.
    pub(crate) fn get(&self, app: &ConnectorId) -> Option<&CatalogApp> {
        self.apps.get(app)
    }

    /// `app`'s metadata, or its slug spelled as a name when none was
    /// shipped: an app added to the overlay table before its metadata is
    /// still listed.
    fn app(&self, app: &ConnectorId) -> CatalogApp {
        self.get(app).cloned().unwrap_or_else(|| CatalogApp {
            id: app.clone(),
            name: name_from_slug(app.as_str()),
            description: None,
            icon_url: None,
            categories: Vec::new(),
            availability: Availability::Available,
        })
    }
}

/// `google_drive` as `Google Drive`.
fn name_from_slug(slug: &str) -> String {
    slug.split(['_', '-'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect::<String>()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// One app in the native catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeApp {
    /// The app as the catalog shows it.
    pub(crate) app: CatalogApp,
    /// Whether the hosted directory lists it too. Overlaid apps and GitHub
    /// are hosted-directory slugs; an app only Connect serves is not.
    pub(crate) hosted_lists_it: bool,
}

/// [`AppDirectory`] over the native sources.
pub(crate) struct NativeAppDirectory<O, F> {
    overlays: O,
    macro_connect_enabled: F,
    connect: Option<Arc<dyn ConnectCatalog>>,
    shipped: Arc<ShippedMetadata>,
}

impl<O, F> NativeAppDirectory<O, F>
where
    O: OverlayCatalog,
    F: MacroConnectEnabledFlagReader,
{
    /// The native catalog over the overlay table, the rollout flag and, when
    /// the process has it, Connect's catalog.
    pub(crate) fn new(
        overlays: O,
        macro_connect_enabled: F,
        connect: Option<Arc<dyn ConnectCatalog>>,
        shipped: Arc<ShippedMetadata>,
    ) -> Self {
        Self {
            overlays,
            macro_connect_enabled,
            connect,
            shipped,
        }
    }

    /// Every app `user` can connect through a native source, by name.
    pub(crate) async fn apps(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<NativeApp>, Report> {
        let overlays = self.overlays.overlays().await?;
        let mut apps: HashMap<ConnectorId, NativeApp> = overlays
            .apps()
            .chain(std::iter::once(&ConnectorId::github()))
            .map(|id| {
                let app = NativeApp {
                    app: self.shipped.app(id),
                    hosted_lists_it: true,
                };
                (id.clone(), app)
            })
            .collect();

        for connect_app in self.connect_apps(user).await {
            for id in &connect_app.ids {
                // Connect's own name, description and icon win; it lists no
                // categories, so the shipped ones stay.
                let categories = self
                    .shipped
                    .get(id)
                    .map(|shipped| shipped.categories.clone())
                    .unwrap_or_default();
                let hosted_lists_it = connect_app.replaces_hosted
                    || apps.get(id).is_some_and(|app| app.hosted_lists_it);
                apps.insert(
                    id.clone(),
                    NativeApp {
                        app: CatalogApp {
                            id: id.clone(),
                            name: connect_app.name.clone(),
                            description: connect_app.description.clone(),
                            icon_url: connect_app.icon_url.clone(),
                            categories,
                            availability: Availability::Available,
                        },
                        hosted_lists_it,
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

/// One page of `apps` matching `search` by name or slug, in their order,
/// from the offset `cursor` holds.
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
impl<O, F> AppDirectory for NativeAppDirectory<O, F>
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
        let apps = self.apps(user).await?.into_iter().map(|native| native.app);
        page(apps.collect(), search, cursor, limit)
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
            .find(|native| native.app.id == *app)
            .map(|native| native.app))
    }

    /// None: a native app's server lists its tools only to a signed-in
    /// user, so nothing is advertised before connecting.
    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }
}
