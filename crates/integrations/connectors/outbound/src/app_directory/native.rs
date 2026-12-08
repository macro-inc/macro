//! The metadata shipped with this crate for the catalog's apps
//! (`native_apps.json`): names, descriptions, icons and categories, keyed by
//! slug. The connector's own listing wins where it has one; an app with
//! neither is listed under its slug, with no icon or description.

use connectors_core::discovery::{CatalogApp, CatalogPage};
use connectors_core::models::ConnectorId;
use rootcause::Report;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

#[cfg(test)]
mod test;

/// The metadata shipped for native apps: one entry per app, keyed by slug.
const SHIPPED_APPS: &str = include_str!("native_apps.json");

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
                };
                Ok::<_, Report>((id, app))
            })
            .collect::<Result<_, _>>()?;

        Ok(Self { apps })
    }

    /// The metadata for `app`, if any was shipped.
    pub(crate) fn get(&self, app: &ConnectorId) -> Option<&CatalogApp> {
        self.apps.get(app)
    }

    /// `app`'s metadata, or its slug spelled as a name when none was
    /// shipped.
    pub(crate) fn app(&self, app: &ConnectorId) -> CatalogApp {
        self.get(app).cloned().unwrap_or_else(|| CatalogApp {
            id: app.clone(),
            name: name_from_slug(app.as_str()),
            description: None,
            icon_url: None,
            categories: Vec::new(),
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
