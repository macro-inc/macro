//! The display metadata Macro ships for apps: names, descriptions, icons
//! and categories, shared by the sources that list those apps.
//!
//! `native_apps.json` holds an entry for every vendor MCP server in
//! `mcp_overlays` (and GitHub), keyed by slug; a test checks the migrated
//! overlay table against it. Its copy was written from each vendor's MCP
//! registry entry and home page, and its icons are the vendor's own. Add an
//! entry with every overlay a migration adds; an app without one is listed
//! under its slug, with no icon or description.
//!
//! `pipedream_apps.json` is a stored snapshot of the apps Pipedream listed,
//! which the Pipedream source lists from (it never reads Pipedream itself)
//! and the hosted sources use to recognise Macro's app ids.

use integrations_core::models::ConnectorId;
use rootcause::Report;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

#[cfg(test)]
mod test;

/// The metadata of the apps Macro serves directly.
const SHIPPED_APPS: &str = include_str!("app_metadata/native_apps.json");

/// The snapshot of Pipedream's app directory.
const PIPEDREAM_SNAPSHOT: &str = include_str!("app_metadata/pipedream_apps.json");

/// One entry as the files store it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredApp {
    name: String,
    description: Option<String>,
    icon_url: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
}

/// One app's display metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShippedApp {
    /// Its slug.
    pub id: ConnectorId,
    /// Its display name.
    pub name: String,
    /// One line on what connecting it enables.
    pub description: Option<String>,
    /// Its icon, as shipped (the core checks it before showing it).
    pub icon_url: Option<String>,
    /// Its categories.
    pub categories: Vec<String>,
}

/// A file of shipped metadata, by slug.
#[derive(Clone, Debug, Default)]
pub struct ShippedMetadata {
    apps: HashMap<ConnectorId, ShippedApp>,
}

impl ShippedMetadata {
    /// The metadata of the apps Macro serves directly (`native_apps.json`).
    pub fn load() -> Result<Self, Report> {
        Self::parse(SHIPPED_APPS)
    }

    /// The stored snapshot of Pipedream's apps (`pipedream_apps.json`).
    pub fn pipedream_snapshot() -> Result<Self, Report> {
        Self::parse(PIPEDREAM_SNAPSHOT)
    }

    /// Metadata from `json`: an object of entries keyed by slug.
    pub fn parse(json: &str) -> Result<Self, Report> {
        let entries: BTreeMap<String, StoredApp> =
            serde_json::from_str(json).map_err(Report::new)?;
        let apps = entries
            .into_iter()
            .map(|(slug, entry)| {
                let id = ConnectorId::parse(&slug).map_err(Report::new)?;
                let app = ShippedApp {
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

    /// Every app with metadata, in no particular order.
    pub fn apps(&self) -> impl Iterator<Item = &ShippedApp> {
        self.apps.values()
    }

    /// `app`'s metadata, if it ships any.
    pub fn get(&self, app: &ConnectorId) -> Option<&ShippedApp> {
        self.apps.get(app)
    }

    /// `app`'s metadata, or its slug in words with nothing else when it
    /// ships none.
    pub fn app(&self, app: &ConnectorId) -> ShippedApp {
        self.get(app).cloned().unwrap_or_else(|| ShippedApp {
            id: app.clone(),
            name: app.display_name(),
            description: None,
            icon_url: None,
            categories: Vec::new(),
        })
    }
}
