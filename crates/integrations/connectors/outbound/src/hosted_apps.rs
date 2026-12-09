//! What the hosted sources (Nango, Composio) share when they read the apps
//! they serve from the vendor: the cache window, the sources above them, and
//! the one-source-per-app rule ([`SOURCE_PRECEDENCE`]) that skips, and
//! logs, a duplicate of an app a higher source serves.

use crate::app_directory::connector::ConnectorAppCatalog;
use connectors_core::catalog::{HostedApps, SOURCE_PRECEDENCE, preferred_source};
use connectors_core::models::ConnectorId;
use connectors_core::ports::SourceKind;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

#[cfg(test)]
mod test;

/// How long one read of a hosted source's apps is reused.
pub(crate) const APPS_TTL: Duration = Duration::from_secs(60);

/// The apps a source serves, as a source below it sees them.
///
/// `#[async_trait]` because a hosted source holds the sources above it as
/// `Arc<dyn AppsAbove>`.
#[async_trait::async_trait]
pub(crate) trait AppsAbove: Send + Sync {
    /// Every app the source serves now; none when it can't be read.
    async fn apps(&self) -> HashSet<ConnectorId>;
}

/// A fixed set, for tests.
#[async_trait::async_trait]
impl AppsAbove for HostedApps {
    async fn apps(&self) -> HashSet<ConnectorId> {
        HostedApps::apps(self).cloned().collect()
    }
}

/// The connector's catalog, as a source below it sees it. Unreadable is no
/// apps, logged: the rules still put the connector first for each user.
pub(crate) struct ConnectorApps(pub(crate) Arc<dyn ConnectorAppCatalog>);

#[async_trait::async_trait]
impl AppsAbove for ConnectorApps {
    async fn apps(&self) -> HashSet<ConnectorId> {
        match self.0.apps().await {
            Ok(listed) => listed.into_iter().flat_map(|app| app.ids).collect(),
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the connector's catalog; duplicates of it are left to the rules");
                HashSet::new()
            }
        }
    }
}

/// The app sources above one hosted source, each with the kind it is.
/// Macro's own GitHub link is always above.
#[derive(Clone, Default)]
pub(crate) struct Above(Vec<(SourceKind, Arc<dyn AppsAbove>)>);

impl Above {
    /// None but Macro's own.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// `apps` too, served by `kind`.
    #[must_use]
    pub(crate) fn with(mut self, kind: SourceKind, apps: Arc<dyn AppsAbove>) -> Self {
        self.0.push((kind, apps));
        self
    }

    /// What each source above serves now, read once for one refresh.
    pub(crate) async fn read(&self) -> Served {
        let mut served = vec![(
            SourceKind::GithubLink,
            HashSet::from([ConnectorId::github()]),
        )];
        for (kind, apps) in &self.0 {
            served.push((*kind, apps.apps().await));
        }
        Served(served)
    }
}

/// What the sources above a hosted source serve, at one read.
pub(crate) struct Served(Vec<(SourceKind, HashSet<ConnectorId>)>);

impl Served {
    /// Whether `source` keeps `app` by [`SOURCE_PRECEDENCE`]. A duplicate of
    /// an app a higher source serves is skipped and logged, naming the app
    /// and both sources.
    pub(crate) fn keeps(&self, app: &ConnectorId, source: SourceKind) -> bool {
        let mut serving: Vec<SourceKind> = self
            .0
            .iter()
            .filter(|(_, apps)| apps.contains(app))
            .map(|(kind, _)| *kind)
            .collect();
        serving.push(source);
        match preferred_source(&serving) {
            Some(kept) if kept == source => true,
            kept => {
                tracing::warn!(
                    app = %app,
                    kept = ?kept,
                    skipped = ?source,
                    "an app two sources serve: keeping the higher one ({SOURCE_PRECEDENCE:?})"
                );
                false
            }
        }
    }
}
