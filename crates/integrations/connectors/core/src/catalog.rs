//! App identity: the slug aliases (rule 4), the overlay lookup that decides
//! when a native server is an app (rule 5), and which apps the connector
//! service (ConnectV2) serves.

use crate::models::{ConnectorId, ServerUrl, Surfaces};
use crate::ports::SourceKind;
use std::collections::{BTreeSet, HashMap, HashSet};

#[cfg(test)]
mod test;

/// GitHub's slug, the app the Macro account link connects.
pub(crate) const GITHUB_SLUG: &str = "github";

/// Pipedream slugs that name the same app as another slug, with the slug
/// they fold to.
const ALIASES: &[(&str, &str)] = &[("slack_v2", "slack")];

/// The app a slug names: itself, or the app it is an alias of.
pub(crate) fn canonical_slug(slug: &str) -> &str {
    ALIASES
        .iter()
        .find(|(alias, _)| *alias == slug)
        .map_or(slug, |(_, canonical)| canonical)
}

/// What users call `app` when its catalog entry can't be read (its
/// directory is down): the slug it folds to, each word capitalized, so
/// `google_sheets` is "Google Sheets" and `slack_v2` is "Slack".
pub fn display_name(app: &ConnectorId) -> String {
    canonical_slug(app.as_str())
        .split(['_', '-'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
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

/// Whether a catalog search for `query` finds the app `app` named `name`
/// whose grant reaches `products`. Letters and digits only, case ignored,
/// are compared, so spacing and punctuation never matter. It finds the app
/// by any part of its name or slug (or an alias slug), by any product
/// ("drive"), by the app and product together ("google drive"), and by the
/// product after the app's initial, the usual shorthand ("gdrive").
pub fn search_matches(app: &ConnectorId, name: &str, products: &[String], query: &str) -> bool {
    let query = search_key(query);
    if query.is_empty() {
        return true;
    }
    let name_key = search_key(name);
    let initial: String = name_key.chars().take(1).collect();
    let mut keys: Vec<String> = slugs_of(app).into_iter().map(search_key).collect();
    keys.push(name_key.clone());
    for product in products {
        let product = search_key(product);
        keys.push(format!("{name_key}{product}"));
        keys.push(format!("{initial}{product}"));
        keys.push(product);
    }
    keys.iter().any(|key| key.contains(&query))
}

/// `text` as search compares it: its letters and digits, lowercased.
fn search_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Every slug that names `app`: its own, then each alias that folds to it.
pub fn slugs_of(app: &ConnectorId) -> Vec<&str> {
    let aliases = ALIASES
        .iter()
        .filter(|(_, canonical)| *canonical == app.as_str())
        .map(|(alias, _)| *alias);

    std::iter::once(app.as_str()).chain(aliases).collect()
}

/// The connector provider a catalog app is one product of (rule 10): the
/// app `<provider>_<server>` is the MCP server `server` that `provider`
/// lists, so Google Drive (`google_drive`) is Google's `drive`. `providers`
/// is the connector's catalog as provider ids with their MCP server names;
/// a provider whose id is no app slug is skipped.
pub fn provider_of_product<'a>(
    app: &ConnectorId,
    providers: impl IntoIterator<Item = (&'a str, &'a [String])>,
) -> Option<ConnectorId> {
    providers.into_iter().find_map(|(provider, servers)| {
        let server = app.as_str().strip_prefix(provider)?.strip_prefix('_')?;
        servers
            .iter()
            .any(|listed| listed == server)
            .then(|| ConnectorId::parse(provider).ok())
            .flatten()
    })
}

/// Every provider id `app` could be a product of: each part of its slug
/// before an `_` (`google` for `google_drive`). Empty for a slug without one,
/// which is never a product.
pub fn product_provider_ids(app: &ConnectorId) -> Vec<&str> {
    let slug = app.as_str();
    slug.match_indices('_')
        .map(|(at, _)| &slug[..at])
        .filter(|provider| !provider.is_empty())
        .collect()
}

/// Catalog apps served by the vendor's own MCP server (`mcp_overlays`).
///
/// Addresses are not unique: several slugs can name one server, and a user's
/// one row at that server stands for every app there.
#[derive(Clone, Debug, Default)]
pub struct Overlays {
    servers: HashMap<ConnectorId, ServerUrl>,
    apps: HashMap<ServerUrl, BTreeSet<ConnectorId>>,
}

impl Overlays {
    /// The overlay table.
    pub fn new(entries: impl IntoIterator<Item = (ConnectorId, ServerUrl)>) -> Self {
        let mut servers = HashMap::new();
        let mut apps: HashMap<ServerUrl, BTreeSet<ConnectorId>> = HashMap::new();
        for (app, url) in entries {
            apps.entry(url.clone()).or_default().insert(app.clone());
            servers.insert(app, url);
        }

        Self { servers, apps }
    }

    /// Whether `app` is overlaid.
    pub fn is_overlaid(&self, app: &ConnectorId) -> bool {
        self.servers.contains_key(app)
    }

    /// Every overlaid app, in no particular order.
    pub fn apps(&self) -> impl Iterator<Item = &ConnectorId> {
        self.servers.keys()
    }

    /// The server `app` is overlaid at, if it is overlaid.
    pub(crate) fn server_of(&self, app: &ConnectorId) -> Option<&ServerUrl> {
        self.servers.get(app)
    }

    /// Every overlaid app whose server is exactly `url`, in slug order;
    /// empty for a server added by URL, whatever it points at.
    pub fn apps_at(&self, url: &ServerUrl) -> impl Iterator<Item = &ConnectorId> {
        self.apps.get(url).into_iter().flatten()
    }
}

/// The apps the connector service (ConnectV2) serves, with the surfaces its
/// catalog lists for each. An app missing here is one it does not serve.
#[derive(Clone, Debug, Default)]
pub(crate) struct ConnectorSupport {
    apps: HashMap<ConnectorId, Surfaces>,
}

impl ConnectorSupport {
    /// The connector's catalog, as far as it is known.
    pub(crate) fn new(entries: impl IntoIterator<Item = (ConnectorId, Surfaces)>) -> Self {
        Self {
            apps: entries.into_iter().collect(),
        }
    }

    /// What the connector provides for `app`, or `None` when it does not
    /// serve it.
    pub(crate) fn surfaces(&self, app: &ConnectorId) -> Option<Surfaces> {
        self.apps.get(app).copied()
    }
}

/// The order in which sources serve an app more than one of them could
/// serve: Macro's own (the GitHub link, and the apps synced outside this
/// crate), then the connector service (Macro Connect), then Nango, then
/// Composio. One source per app: a lower source's duplicate is skipped.
///
/// The one place this rule lives: the rules ([`crate::resolve`]) and each
/// hosted source's app list follow it.
pub const SOURCE_PRECEDENCE: [SourceKind; 4] = [
    SourceKind::GithubLink,
    SourceKind::ConnectV2,
    SourceKind::Nango,
    SourceKind::Composio,
];

/// The source that serves an app among `serving` (every source that could),
/// by [`SOURCE_PRECEDENCE`]; `None` when none of those sources serves it.
pub fn preferred_source(serving: &[SourceKind]) -> Option<SourceKind> {
    SOURCE_PRECEDENCE
        .into_iter()
        .find(|source| serving.contains(source))
}

/// The apps a hosted source (Nango, Composio) serves under `connect-v2`,
/// read from the source itself (Nango's integrations, Composio's enabled
/// auth configs), never configured in Macro, less any app a source above it
/// serves. Empty when the source is not configured or can't be read, so the
/// rules never name it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostedApps {
    apps: HashSet<ConnectorId>,
}

/// The apps Nango serves.
pub type NangoApps = HostedApps;

/// The apps Composio serves.
pub type ComposioApps = HostedApps;

impl HostedApps {
    /// The apps.
    pub fn new(apps: impl IntoIterator<Item = ConnectorId>) -> Self {
        Self {
            apps: apps.into_iter().collect(),
        }
    }

    /// Whether the source serves `app`.
    pub fn serves(&self, app: &ConnectorId) -> bool {
        self.apps.contains(app)
    }

    /// Every app, in no particular order.
    pub fn apps(&self) -> impl Iterator<Item = &ConnectorId> {
        self.apps.iter()
    }
}
