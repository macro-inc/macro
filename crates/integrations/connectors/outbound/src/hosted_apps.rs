//! What the hosted sources (Nango, Composio) share when they read the apps
//! they serve from the vendor: the app id a vendor's slug is
//! ([`MacroAppIds`]), the bounded, cached read ([`AppsCache`]), the sources
//! above them, the one-source-per-app rule ([`SOURCE_PRECEDENCE`]) that
//! skips, and logs, a duplicate of an app a higher source serves, and the
//! most of a proxied answer either reads ([`API_BODY_LIMIT`]).

use crate::app_directory::connector::ConnectorAppCatalog;
use crate::app_directory::native::ShippedMetadata;
use connectors_core::catalog::{HostedApps, SOURCE_PRECEDENCE, preferred_source};
use connectors_core::models::ConnectorId;
use connectors_core::ports::SourceKind;
use rootcause::Report;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::time::Instant;

#[cfg(test)]
mod test;

/// How long one read of a hosted source's apps is reused.
pub(crate) const APPS_TTL: Duration = Duration::from_secs(60);

/// The longest one read of a vendor's app list (or one of Nango's provider
/// reads) may take. Every resolution for a user on the source's flag waits
/// on it when the cache is cold, so a vendor that hangs costs this, not the
/// HTTP client's whole timeout.
pub(crate) const APPS_READ_TIMEOUT: Duration = Duration::from_secs(3);

/// How long a failed or timed-out read is answered as no apps before the
/// vendor is asked again, so an outage costs one read per window, not one
/// per resolution.
pub(crate) const APPS_RETRY_AFTER: Duration = Duration::from_secs(15);

/// The most of an app's proxied answer a hosted source reads (Nango's and
/// Composio's proxies); over it, the call fails.
pub(crate) const API_BODY_LIMIT: u64 = 16 * 1024 * 1024;

/// The app ids Macro ships metadata for (its native apps and Pipedream's
/// directory snapshot), for naming a vendor's slug as Macro's app id.
pub(crate) struct MacroAppIds {
    ids: HashSet<ConnectorId>,
    /// Each id with `_` and `-` removed; `None` where two ids squash alike.
    squashed: HashMap<String, Option<ConnectorId>>,
}

impl MacroAppIds {
    /// The ids shipped with this crate.
    pub(crate) fn load() -> Result<Self, Report> {
        let native = ShippedMetadata::load()?;
        let pipedream = ShippedMetadata::pipedream_snapshot()?;
        Ok(Self::new(
            native
                .apps()
                .chain(pipedream.apps())
                .map(|app| app.id.clone()),
        ))
    }

    /// Over `ids`.
    pub(crate) fn new(ids: impl IntoIterator<Item = ConnectorId>) -> Self {
        let ids: HashSet<ConnectorId> = ids.into_iter().collect();
        let mut squashed: HashMap<String, Option<ConnectorId>> = HashMap::new();
        for id in &ids {
            squashed
                .entry(squash(id.as_str()))
                .and_modify(|kept| *kept = None)
                .or_insert_with(|| Some(id.clone()));
        }
        Self { ids, squashed }
    }

    /// The app id a vendor's `slug` is: its entry in the source's `aliases`
    /// (vendor slug, Macro id); else the slug with `-` as `_` when Macro
    /// knows that id; else the one Macro id that is the same with `_` and
    /// `-` removed (`googledrive` is `google_drive`); else the slug with `-`
    /// as `_`, an app Macro has no metadata for. `None` when that is not an
    /// app id.
    pub(crate) fn app_for(&self, slug: &str, aliases: &[(&str, &str)]) -> Option<ConnectorId> {
        if let Some((_, id)) = aliases.iter().find(|(vendor, _)| *vendor == slug) {
            return ConnectorId::parse(id).ok();
        }
        let underscored = ConnectorId::parse(&slug.replace('-', "_")).ok();
        if let Some(id) = underscored.as_ref().filter(|id| self.ids.contains(*id)) {
            return Some(id.clone());
        }
        if let Some(Some(id)) = self.squashed.get(&squash(slug)) {
            return Some(id.clone());
        }
        underscored
    }
}

/// `slug` without `_` and `-`.
fn squash(slug: &str) -> String {
    slug.chars()
        .filter(|character| !matches!(character, '_' | '-'))
        .collect()
}

/// `read`, a read of a vendor's app list, or `None` when it fails or takes
/// longer than [`APPS_READ_TIMEOUT`] (logged, naming `what`).
pub(crate) async fn bounded<T>(
    what: &'static str,
    read: impl Future<Output = Result<T, Report>>,
) -> Option<T> {
    match tokio::time::timeout(APPS_READ_TIMEOUT, read).await {
        Ok(Ok(answer)) => Some(answer),
        Ok(Err(error)) => {
            tracing::warn!(error = ?error, what, "could not read a hosted source's apps");
            None
        }
        Err(_) => {
            tracing::warn!(timeout = ?APPS_READ_TIMEOUT, what, "reading a hosted source's apps timed out");
            None
        }
    }
}

/// Where an [`AppsCache`] answer came from, for the read's span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheRead {
    /// The cache, within its window.
    Cached,
    /// A read of the vendor.
    Read,
    /// A read of the vendor that failed or timed out: no apps, kept for
    /// [`APPS_RETRY_AFTER`].
    Failed,
}

/// One hosted source's app list: read at most once at a time, kept for
/// [`APPS_TTL`], and a failure kept as no apps for [`APPS_RETRY_AFTER`].
pub(crate) struct AppsCache<T> {
    kept: Mutex<Option<(Arc<T>, Instant)>>,
    /// Held while the vendor is read, so callers arriving together on a cold
    /// cache share one read.
    reading: tokio::sync::Mutex<()>,
}

impl<T> Default for AppsCache<T> {
    fn default() -> Self {
        Self {
            kept: Mutex::new(None),
            reading: tokio::sync::Mutex::new(()),
        }
    }
}

impl<T: Default> AppsCache<T> {
    /// The kept apps, or `read`'s answer. `read` answers `None` when the
    /// vendor can't be read in time ([`bounded`]).
    pub(crate) async fn get<F>(&self, read: F) -> (Arc<T>, CacheRead)
    where
        F: Future<Output = Option<T>>,
    {
        if let Some(apps) = self.fresh() {
            return (apps, CacheRead::Cached);
        }
        let _reading = self.reading.lock().await;
        // Another caller may have read while this one waited.
        if let Some(apps) = self.fresh() {
            return (apps, CacheRead::Cached);
        }

        let (apps, window, outcome) = match read.await {
            Some(apps) => (Arc::new(apps), APPS_TTL, CacheRead::Read),
            None => (Arc::default(), APPS_RETRY_AFTER, CacheRead::Failed),
        };
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Arc::clone(&apps), Instant::now() + window));
        (apps, outcome)
    }

    /// The kept apps, if any are fresh, without reading the vendor.
    pub(crate) fn peek(&self) -> Option<Arc<T>> {
        self.fresh()
    }

    fn fresh(&self) -> Option<Arc<T>> {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|(_, until)| Instant::now() < *until)
            .map(|(apps, _)| Arc::clone(apps))
    }
}

/// The apps a source serves, as a source below it sees them.
///
/// `#[async_trait]` because a hosted source holds the sources above it as
/// `Arc<dyn AppsAbove>`.
#[async_trait::async_trait]
pub(crate) trait AppsAbove: Send + Sync {
    /// Every app the source serves now; none when it can't be read.
    async fn apps(&self) -> HashSet<ConnectorId>;

    /// The apps the source last read, without reading it: for a log that
    /// must never wait on the source.
    async fn apps_if_read(&self) -> HashSet<ConnectorId> {
        self.apps().await
    }

    /// Every app the source serves now, each with the vendor logo the
    /// source lists for it, if any: the catalog's icon for an app Macro
    /// ships none for.
    async fn apps_with_logos(&self) -> HashMap<ConnectorId, Option<String>> {
        self.apps()
            .await
            .into_iter()
            .map(|app| (app, None))
            .collect()
    }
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

    /// What each source above serves now, read together once for one
    /// refresh. A source not read within [`APPS_READ_TIMEOUT`] is taken as
    /// serving nothing (logged): the rules still put it first per user.
    pub(crate) async fn read(&self) -> Served {
        let mut served = vec![(
            SourceKind::GithubLink,
            HashSet::from([ConnectorId::github()]),
        )];
        let read = futures::future::join_all(self.0.iter().map(|(kind, apps)| async move {
            let apps = tokio::time::timeout(APPS_READ_TIMEOUT, apps.apps())
                .await
                .unwrap_or_else(|_| {
                    tracing::warn!(source = ?kind, "reading the apps of a source above timed out; its duplicates are left to the rules");
                    HashSet::new()
                });
            (*kind, apps)
        }))
        .await;
        served.extend(read);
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
