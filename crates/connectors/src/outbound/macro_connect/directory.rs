//! Connect's own catalog as an [`AppDirectory`]: what a user on Macro
//! Connect browses while the hosted directory cannot answer.

use crate::domain::discovery::{
    AppDirectory, AppTool, CONNECT_CURSOR_PREFIX, CatalogApp, CatalogPage,
};
use crate::domain::models::ConnectorId;
use crate::outbound::macro_connect::source::macro_slugs;
use crate::outbound::macro_connect::vendor::ConnectVendor;
use connect_client::wire;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::HashSet;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Connect's catalog, as Macro addresses its apps.
pub(crate) struct ConnectAppDirectory {
    vendor: Arc<dyn ConnectVendor>,
    /// Connect's base URL, which its catalog's icon paths are relative to.
    base_url: String,
}

impl ConnectAppDirectory {
    /// The directory of `vendor`'s catalog, served from `base_url`.
    pub(crate) fn new(vendor: Arc<dyn ConnectVendor>, base_url: &str) -> Self {
        Self {
            vendor,
            base_url: base_url.trim_end_matches('/').to_owned(),
        }
    }

    async fn apps(&self) -> Result<Vec<CatalogApp>, Report> {
        Ok(catalog_apps(&self.vendor.catalog().await?, &self.base_url))
    }
}

/// Connect's entries as catalog apps, in the catalog's order: each under the
/// first slug Macro addresses it by, once. An entry with no slug that is an
/// app is left out.
pub(crate) fn catalog_apps(entries: &[wire::CatalogEntry], base_url: &str) -> Vec<CatalogApp> {
    let mut seen = HashSet::new();
    entries
        .iter()
        .filter_map(|entry| {
            let id = macro_slugs(entry)
                .iter()
                .find_map(|slug| ConnectorId::parse(slug).ok())?;
            seen.insert(id.clone()).then(|| CatalogApp {
                id,
                name: entry.name.clone(),
                description: Some(entry.description.trim())
                    .filter(|description| !description.is_empty())
                    .map(str::to_owned),
                icon_url: entry
                    .icon_url
                    .as_deref()
                    .and_then(|icon| icon_url(base_url, icon)),
                categories: Vec::new(),
            })
        })
        .collect()
}

/// An icon Connect lists, as an address the browser can load: a path is
/// Connect's own, anything else must already be an `https` URL.
fn icon_url(base_url: &str, icon: &str) -> Option<String> {
    if icon.starts_with('/') {
        Some(format!("{base_url}{icon}"))
    } else {
        icon.starts_with("https://").then(|| icon.to_owned())
    }
}

/// One page of `apps`: those whose name or slug contains `search`, ignoring
/// case, from the offset `cursor` names. A cursor that is not one of these
/// is an error.
pub(crate) fn page_of(
    apps: Vec<CatalogApp>,
    search: Option<&str>,
    cursor: Option<&str>,
    limit: u32,
) -> Result<CatalogPage, Report> {
    let offset = match cursor {
        None => 0,
        Some(cursor) => cursor
            .strip_prefix(CONNECT_CURSOR_PREFIX)
            .and_then(|offset| offset.parse::<usize>().ok())
            .ok_or_else(|| rootcause::report!("not a cursor into Connect's catalog"))?,
    };
    let needle = search.map(str::to_lowercase);
    let matching: Vec<CatalogApp> = apps
        .into_iter()
        .filter(|app| {
            needle.as_deref().is_none_or(|needle| {
                app.name.to_lowercase().contains(needle) || app.id.as_str().contains(needle)
            })
        })
        .collect();

    let limit = usize::try_from(limit.max(1)).unwrap_or(usize::MAX);
    let end = offset.saturating_add(limit);
    let next_cursor = (end < matching.len()).then(|| format!("{CONNECT_CURSOR_PREFIX}{end}"));
    let apps = matching.into_iter().skip(offset).take(limit).collect();

    Ok(CatalogPage { apps, next_cursor })
}

#[async_trait::async_trait]
impl AppDirectory for ConnectAppDirectory {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, Report> {
        page_of(self.apps().await?, search, cursor, limit)
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        Ok(self
            .apps()
            .await?
            .into_iter()
            .find(|entry| entry.id == *app))
    }

    /// Connect lists no tools before the user connects the app.
    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        Ok(Vec::new())
    }
}

