//! The `mcp_overlays` table: Macro's built-in directory of vendors' MCP
//! servers (app slug → server URL). It partitions the `mcp_servers` rows
//! between the two sources that read them: a row at a built-in address is
//! the native source's (that app), any other the custom source's (a server
//! the user added by URL). Which integration a row counts as is still the
//! catalog rows' call.

use integrations_core::models::{ConnectorId, ServerUrl};
use rootcause::Report;
use sqlx::PgPool;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// How long a read of the table is reused. Rows change only with a
/// migration, and every resolution reads them.
const OVERLAYS_TTL: Duration = Duration::from_secs(5 * 60);

/// Vendors' own MCP servers by app slug.
///
/// Addresses are not unique: several slugs can name one server, and a user's
/// one row at that server stands for every app there.
#[derive(Clone, Debug, Default)]
pub struct Overlays {
    servers: HashMap<ConnectorId, ServerUrl>,
    apps: HashMap<ServerUrl, BTreeSet<ConnectorId>>,
}

impl Overlays {
    /// The table of `entries`.
    pub fn new(entries: impl IntoIterator<Item = (ConnectorId, ServerUrl)>) -> Self {
        let mut servers = HashMap::new();
        let mut apps: HashMap<ServerUrl, BTreeSet<ConnectorId>> = HashMap::new();
        for (app, url) in entries {
            apps.entry(url.clone()).or_default().insert(app.clone());
            servers.insert(app, url);
        }

        Self { servers, apps }
    }

    /// Whether `app` has a vendor server here.
    pub fn is_overlaid(&self, app: &ConnectorId) -> bool {
        self.servers.contains_key(app)
    }

    /// Every app with a vendor server, in no particular order.
    pub fn apps(&self) -> impl Iterator<Item = &ConnectorId> {
        self.servers.keys()
    }

    /// The server `app` is at, if it has one.
    pub fn server_of(&self, app: &ConnectorId) -> Option<&ServerUrl> {
        self.servers.get(app)
    }

    /// Every app whose server is exactly `url`, in slug order; empty for any
    /// other server.
    pub fn apps_at(&self, url: &ServerUrl) -> impl Iterator<Item = &ConnectorId> {
        self.apps.get(url).into_iter().flatten()
    }

    /// Whether `url` is in the built-in directory, in any spelling: a row
    /// there is the native source's, never the custom source's. GitHub's
    /// address always is, listed or not: the account link owns it.
    pub fn is_built_in(&self, url: &ServerUrl) -> bool {
        self.apps.contains_key(url) || crate::mcp_servers::models::is_github(url)
    }
}

/// The overlay table as it stands. Object-safe (`#[async_trait]`): the
/// source holds it as a trait object, and tests swap in a fixed one.
#[async_trait::async_trait]
pub trait OverlayCatalog: Send + Sync {
    /// The table as it stands.
    async fn overlays(&self) -> Result<Overlays, Report>;
}

#[async_trait::async_trait]
impl<O: OverlayCatalog + ?Sized> OverlayCatalog for Arc<O> {
    async fn overlays(&self) -> Result<Overlays, Report> {
        O::overlays(self).await
    }
}

/// [`OverlayCatalog`] over `mcp_overlays`, cached.
pub struct PgOverlayCatalog {
    pool: PgPool,
    cached: tokio::sync::Mutex<Option<(Instant, Overlays)>>,
}

impl PgOverlayCatalog {
    /// The overlay table in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            cached: tokio::sync::Mutex::new(None),
        }
    }

    #[tracing::instrument(name = "overlays.read", skip_all, err)]
    async fn read(&self) -> Result<Overlays, Report> {
        let rows = sqlx::query!("SELECT app_slug, server_url FROM mcp_overlays ORDER BY app_slug")
            .fetch_all(&self.pool)
            .await
            .map_err(Report::new)?;

        // The table's checks admit only valid slugs and https URLs; a row
        // that still fails to parse is skipped, not allowed to hide the rest.
        let entries = rows.into_iter().filter_map(|row| {
            let app = ConnectorId::parse(&row.app_slug)
                .inspect_err(|error| tracing::warn!(error = ?error, "skipping an overlay"))
                .ok()?;
            let url = ServerUrl::parse(&row.server_url)
                .inspect_err(|error| tracing::warn!(error = ?error, "skipping an overlay"))
                .ok()?;
            Some((app, url))
        });
        Ok(Overlays::new(entries))
    }
}

#[async_trait::async_trait]
impl OverlayCatalog for PgOverlayCatalog {
    async fn overlays(&self) -> Result<Overlays, Report> {
        // Held across the read so concurrent misses make one query.
        let mut cached = self.cached.lock().await;
        if let Some((read_at, overlays)) = cached.as_ref()
            && read_at.elapsed() < OVERLAYS_TTL
        {
            return Ok(overlays.clone());
        }

        let overlays = self.read().await?;
        *cached = Some((Instant::now(), overlays.clone()));
        Ok(overlays)
    }
}

/// The overlay table as a fixed value, for tests (feature `test-fakes`).
#[cfg(any(test, feature = "test-fakes"))]
pub struct FakeOverlays(pub Overlays);

#[cfg(any(test, feature = "test-fakes"))]
#[async_trait::async_trait]
impl OverlayCatalog for FakeOverlays {
    async fn overlays(&self) -> Result<Overlays, Report> {
        Ok(self.0.clone())
    }
}
