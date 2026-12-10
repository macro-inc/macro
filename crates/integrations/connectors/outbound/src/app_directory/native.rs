//! The catalog Macro serves without the hosted directory: the apps a user
//! can connect through a native source.
//!
//! That is every overlaid app (the vendor's own MCP server) and GitHub (the
//! account link). Their names, descriptions, icons and categories come from
//! the metadata shipped with this crate (`native_apps.json`).
//!
//! `native_apps.json` holds an entry for every overlaid app, keyed by slug
//! (a test checks the migrated overlay table against it). Its copy was
//! written from each vendor's MCP registry entry and home page, its icons
//! are the vendor's own, and its categories are the hosted directory's
//! vocabulary. Add an entry with every overlay a migration adds; an app
//! without one is listed under its slug, with no icon or description.

use connectors_core::catalog;
use connectors_core::discovery::{AppDirectory, AppTool, Availability, CatalogApp, CatalogPage};
use connectors_core::models::{ConnectorId, Provider};
use connectors_core::ports::OverlayCatalog;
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
        let mut snapshot = Self::parse(PIPEDREAM_SNAPSHOT)?;
        for app in snapshot.apps.values_mut() {
            app.provider = Provider::Pipedream;
        }
        Ok(snapshot)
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
                    products: Vec::new(),
                    surfaces: None,
                    availability: Availability::Available,
                    // The vendor's own server, unless a directory says
                    // otherwise.
                    provider: Provider::Custom,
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
    pub(crate) fn app(&self, app: &ConnectorId) -> CatalogApp {
        self.get(app).cloned().unwrap_or_else(|| CatalogApp {
            id: app.clone(),
            name: name_from_slug(app.as_str()),
            description: None,
            icon_url: None,
            categories: Vec::new(),
            products: Vec::new(),
            surfaces: None,
            availability: Availability::Available,
            provider: Provider::Custom,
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
    /// are hosted-directory slugs.
    pub(crate) hosted_lists_it: bool,
}

/// [`AppDirectory`] over the native sources.
pub(crate) struct NativeAppDirectory<O> {
    overlays: O,
    shipped: Arc<ShippedMetadata>,
}

impl<O> NativeAppDirectory<O>
where
    O: OverlayCatalog,
{
    /// The native catalog over the overlay table.
    pub(crate) fn new(overlays: O, shipped: Arc<ShippedMetadata>) -> Self {
        Self { overlays, shipped }
    }

    /// Every app a user can connect through a native source, by name.
    pub(crate) async fn apps(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<NativeApp>, Report> {
        let overlays = self.overlays.overlays().await?;
        let apps: HashMap<ConnectorId, NativeApp> = overlays
            .apps()
            .chain(std::iter::once(&ConnectorId::github()))
            .map(|id| {
                let app = NativeApp {
                    app: CatalogApp {
                        provider: native_provider(id),
                        ..self.shipped.app(id)
                    },
                    hosted_lists_it: true,
                };
                (id.clone(), app)
            })
            .collect();

        let mut apps: Vec<NativeApp> = apps.into_values().collect();
        apps.sort_by(|left, right| {
            (left.app.name.to_lowercase(), &left.app.id)
                .cmp(&(right.app.name.to_lowercase(), &right.app.id))
        });
        Ok(apps)
    }
}

/// Who serves an app a native source connects: GitHub is Macro's own (the
/// account link); any other is its vendor's own server.
fn native_provider(app: &ConnectorId) -> Provider {
    match *app == ConnectorId::github() {
        true => Provider::Macro,
        false => Provider::Custom,
    }
}

/// One page of `apps` matching `search` (by name, slug or product, as
/// [`catalog::search_matches`] says), in their order,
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
    let matching: Vec<CatalogApp> = apps
        .into_iter()
        .filter(|app| {
            search.is_none_or(|search| {
                catalog::search_matches(&app.id, &app.name, &app.products, search)
            })
        })
        .collect();

    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let end = offset.saturating_add(limit);
    let next_cursor = (end < matching.len()).then(|| end.to_string());
    let apps = matching.into_iter().skip(offset).take(limit).collect();

    Ok(CatalogPage {
        apps,
        next_cursor,
        incomplete: false,
    })
}

#[async_trait::async_trait]
impl<O> AppDirectory for NativeAppDirectory<O>
where
    O: OverlayCatalog,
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
