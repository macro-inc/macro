//! App identity: slug aliases and the apps Macro Connect serves.

use crate::models::{ConnectorId, Surfaces};
use std::collections::HashMap;

#[cfg(test)]
mod test;

/// GitHub's slug, the app the Macro account link connects.
pub(crate) const GITHUB_SLUG: &str = "github";

/// App slugs that name the same app as another slug, with the slug
/// they fold to.
const ALIASES: &[(&str, &str)] = &[("slack_v2", "slack")];

/// The app a slug names: itself, or the app it is an alias of.
pub(crate) fn canonical_slug(slug: &str) -> &str {
    ALIASES
        .iter()
        .find(|(alias, _)| *alias == slug)
        .map_or(slug, |(_, canonical)| canonical)
}

/// Every slug that names `app`: its own, then each alias that folds to it.
pub fn slugs_of(app: &ConnectorId) -> Vec<&str> {
    let aliases = ALIASES
        .iter()
        .filter(|(_, canonical)| *canonical == app.as_str())
        .map(|(alias, _)| *alias);

    std::iter::once(app.as_str()).chain(aliases).collect()
}

/// The apps Macro Connect serves, with the surfaces its catalog lists for
/// each. An app missing here is one Connect does not support.
#[derive(Clone, Debug, Default)]
pub(crate) struct ConnectSupport {
    apps: HashMap<ConnectorId, Surfaces>,
}

impl ConnectSupport {
    /// Connect's catalog, as far as it is known.
    pub(crate) fn new(entries: impl IntoIterator<Item = (ConnectorId, Surfaces)>) -> Self {
        Self {
            apps: entries.into_iter().collect(),
        }
    }

    /// What Connect provides for `app`, or `None` when it does not serve it.
    pub(crate) fn surfaces(&self, app: &ConnectorId) -> Option<Surfaces> {
        self.apps.get(app).copied()
    }
}
