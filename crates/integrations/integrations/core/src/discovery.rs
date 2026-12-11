//! The catalog of connectable apps: browsing it, and what one app offers to
//! a user who has not connected it yet.
//!
//! One entry per integration in the catalog tables, named and described as
//! the catalog names it ([`IntegrationApp`](crate::serving::IntegrationApp)),
//! else as its source's own catalog lists it
//! ([`Source::apps`](crate::source::Source::apps)), with that catalog's icon
//! and categories;
//! an endpoint of another integration (`part_of`) is never listed alone. A
//! catalog entry names an app, never a source. Whether the user holds the
//! app comes from the same resolution chat and agents get, never from a
//! store's rows. [`Connectors`](crate::service::Connectors) implements it.

use crate::models::{ConnectorId, Result, Status, Surfaces};
use crate::serving::Notice;
use crate::source::Provider;
use macro_user_id::user_id::MacroUserIdStr;

#[cfg(test)]
mod test;

/// The page size when the caller names none.
pub const DEFAULT_PAGE_SIZE: u32 = 20;
/// The largest page a caller may ask for.
pub const MAX_PAGE_SIZE: u32 = 50;
/// The most advertised tools an inspection returns.
pub const MAX_TOOLS: usize = 100;

/// One connectable app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogApp {
    /// The app.
    pub id: ConnectorId,
    /// Its display name.
    pub name: String,
    /// One line on what connecting it enables.
    pub description: Option<String>,
    /// Its source's icon for it (the vendor's or a monogram); `None` only
    /// when that source's catalog could not be read.
    pub icon_url: Option<String>,
    /// Its source's categories for it.
    pub categories: Vec<String>,
    /// The products a grant through it reaches, by display name, where its
    /// source lists several (Connect's Google: Drive, Docs, Sheets); empty
    /// otherwise.
    pub products: Vec<String>,
    /// What connecting it provides, MCP tools and/or the REST API, where its
    /// source's catalog could say.
    pub surfaces: Option<Surfaces>,
    /// Whether it can be connected now.
    pub availability: Availability,
    /// What the catalog tells users about it (an outage on the row new
    /// connections go to, or why it can't be connected); never names a source.
    pub notices: Vec<Notice>,
    /// Who provides new connections to it: the serving row's source, or
    /// for an entry no row serves, the source of the row that changed last.
    pub provider: Provider,
}

/// Whether a catalog app can be connected now. A degraded serving row is
/// still available, with an outage notice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Availability {
    /// It can be connected.
    #[default]
    Available,
    /// Listed, but no row takes new connections to it.
    Unavailable,
}

impl Availability {
    /// Whether the app can be connected now.
    pub fn is_available(self) -> bool {
        self == Self::Available
    }
}

/// One page of the catalog, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogPage {
    /// The apps on this page, in display order.
    pub apps: Vec<CatalogApp>,
    /// The cursor for the next page; `None` on the last.
    pub next_cursor: Option<String>,
    /// Whether some apps are left out because a part of the catalog could
    /// not be read just now.
    pub incomplete: bool,
}

/// The page of `apps` (in display order) matching `search` (by name, id,
/// description or product, as [`search_matches`] says),
/// from `cursor` (an offset), at most `limit` long.
pub(crate) fn page(
    apps: Vec<CatalogApp>,
    search: Option<&str>,
    cursor: Option<&str>,
    limit: u32,
) -> Result<CatalogPage, rootcause::Report> {
    let offset = match cursor {
        Some(cursor) => cursor
            .parse::<usize>()
            .map_err(|_| rootcause::report!("not a catalog cursor"))?,
        None => 0,
    };
    // Apps found by name, id or product first, then those found only by
    // their description, each in display order.
    let mut matching: Vec<(SearchMatch, CatalogApp)> = apps
        .into_iter()
        .filter_map(|app| match search {
            None => Some((SearchMatch::Name, app)),
            Some(search) => search_match(
                &app.id,
                &app.name,
                app.description.as_deref(),
                &app.products,
                search,
            )
            .map(|found| (found, app)),
        })
        .collect();
    matching.sort_by_key(|(found, _)| *found);
    let matching: Vec<CatalogApp> = matching.into_iter().map(|(_, app)| app).collect();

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

/// What users call a product a provider's grant reaches, from the name its
/// source lists it under: each word capitalized, a word of two letters or
/// fewer in capitals, so `drive` is "Drive" and `entra-id` is "Entra ID".
pub fn product_name(server: &str) -> String {
    server
        .split(['_', '-'])
        .filter(|word| !word.is_empty())
        .map(|word| match word.chars().count() <= 2 {
            true => word.to_uppercase(),
            false => {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// How a catalog search found an app, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SearchMatch {
    /// By its name, id or a product.
    Name,
    /// Only by its description.
    Description,
}

/// Whether a catalog search for `query` finds the app `app` named `name`,
/// described by `description`, whose grant reaches `products`. Letters and
/// digits only, case ignored, are compared, so spacing and punctuation never
/// matter. It finds the app by any part of its name or slug, by any product
/// ("drive"), by the app and product together ("google drive"), by the
/// product after the app's initial, the usual shorthand ("gdrive"), and from
/// the start of any word of its description ("spreadsheets").
pub fn search_matches(
    app: &ConnectorId,
    name: &str,
    description: Option<&str>,
    products: &[String],
    query: &str,
) -> bool {
    search_match(app, name, description, products, query).is_some()
}

/// How [`search_matches`] finds the app, if it does.
pub fn search_match(
    app: &ConnectorId,
    name: &str,
    description: Option<&str>,
    products: &[String],
    query: &str,
) -> Option<SearchMatch> {
    let query = search_key(query);
    if query.is_empty() {
        return Some(SearchMatch::Name);
    }
    let name_key = search_key(name);
    let initial: String = name_key.chars().take(1).collect();
    let mut keys = vec![search_key(app.as_str()), name_key.clone()];
    for product in products {
        let product = search_key(product);
        keys.push(format!("{name_key}{product}"));
        keys.push(format!("{initial}{product}"));
        keys.push(product);
    }
    if keys.iter().any(|key| key.contains(&query)) {
        return Some(SearchMatch::Name);
    }
    description
        .is_some_and(|description| description_matches(description, &query))
        .then_some(SearchMatch::Description)
}

/// Whether `query` (a search key) starts at the start of a word of
/// `description`, running on over the words after it: "docs" and "google
/// docs" find "documents in Google Docs", "sheet" finds "Sheets", but "eet"
/// finds nothing, so a short query does not match the middle of a word.
fn description_matches(description: &str, query: &str) -> bool {
    let words: Vec<String> = description
        .split(|c: char| !c.is_alphanumeric())
        .map(search_key)
        .filter(|word| !word.is_empty())
        .collect();
    (0..words.len()).any(|start| words[start..].concat().starts_with(query))
}

/// `text` as search compares it: its letters and digits, lowercased.
fn search_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// An action an app advertises. Listing it neither loads nor runs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppTool {
    /// The upstream tool name.
    pub name: String,
    /// What it does.
    pub description: String,
}

/// What one app offers, and where the user stands with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppDetails {
    /// The app.
    pub app: CatalogApp,
    /// The user's status, as the rules decide it.
    pub status: Status,
    /// The actions it advertises before it is connected, at most
    /// [`MAX_TOOLS`]; empty while no source advertises any.
    pub tools: Vec<AppTool>,
    /// Whether some advertised actions were left out.
    pub tools_truncated: bool,
}

/// Browsing the catalog of connectable apps.
pub trait ConnectorCatalogService: Send + Sync + 'static {
    /// A page of apps matching `search` by name, or of every app. `limit`
    /// is clamped to 1..=50 and defaults to 20.
    fn search(
        &self,
        user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> impl Future<Output = Result<CatalogPage>> + Send;

    /// What `app` offers and the user's status with it; `None` when the
    /// catalog has no such app.
    fn inspect(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> impl Future<Output = Result<Option<AppDetails>>> + Send;
}
