//! The `sources`, `integration_sources` and `integration_apps` tables: read
//! through a short process-wide cache ([`PgCatalogStore`]), written only
//! through [`PgCatalogWriter`] behind the catalog admin service, with history
//! in `integration_catalog_history`. (The view `integrations` is
//! `integration_sources` under its old name, for code still running that
//! reads it; nothing here does.)

use chrono::{DateTime, Utc};
use integrations_core::models::ConnectorId;
use integrations_core::ports::{CatalogChange, CatalogChanged, CatalogStore, CatalogWriter};
use integrations_core::serving::{
    CatalogTable, EndpointName, Icon, IntegrationApp, IntegrationRow, ServingStatus, SourceAppId,
    SourceState,
};
use integrations_core::source::SourceId;
use rootcause::Report;
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// How long a read of the tables is reused. Operators change them rarely,
/// and every catalog read and resolution reads them.
const CATALOG_TTL: Duration = Duration::from_secs(60);

/// [`CatalogStore`] over the tables. A failed read is not cached, and fails
/// the caller: the catalog is never guessed.
pub struct PgCatalogStore {
    pool: PgPool,
    sources: KnownSources,
    ttl: Duration,
    cached: tokio::sync::Mutex<Option<(Instant, Arc<CatalogTable>)>>,
}

impl PgCatalogStore {
    /// The tables in `pool`, each read reused for a minute. `sources` are
    /// the ids this process registered: rows naming any other are left out
    /// (logged once).
    pub fn new(pool: PgPool, sources: impl IntoIterator<Item = SourceId>) -> Self {
        Self::with_ttl(pool, sources, CATALOG_TTL)
    }

    /// The tables in `pool`, read afresh every time: for the write path,
    /// whose checks must see the tables as they stand.
    pub fn uncached(pool: PgPool, sources: impl IntoIterator<Item = SourceId>) -> Self {
        Self::with_ttl(pool, sources, Duration::ZERO)
    }

    fn with_ttl(pool: PgPool, sources: impl IntoIterator<Item = SourceId>, ttl: Duration) -> Self {
        Self {
            pool,
            sources: KnownSources::new(sources),
            ttl,
            cached: tokio::sync::Mutex::new(None),
        }
    }

    /// The tables, in one snapshot.
    #[tracing::instrument(
        name = "connectors.catalog.read",
        skip_all,
        fields(sources = tracing::field::Empty, rows = tracing::field::Empty),
        err
    )]
    async fn read_tables(&self) -> Result<CatalogTable, Report> {
        let mut transaction = self.pool.begin().await.map_err(Report::new)?;
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *transaction)
            .await
            .map_err(Report::new)?;
        // Callers wait on this read behind the cache's lock: a hung one
        // fails rather than holding them all.
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *transaction)
            .await
            .map_err(Report::new)?;
        let table = load_tables(&mut transaction, &self.sources).await?;
        transaction.commit().await.map_err(Report::new)?;

        let span = tracing::Span::current();
        span.record("sources", table.sources().count());
        span.record("rows", table.rows().len());
        Ok(table)
    }
}

/// The source ids a process registered: a stored id is read as one of them.
#[derive(Clone, Debug)]
struct KnownSources(Vec<SourceId>);

impl KnownSources {
    fn new(sources: impl IntoIterator<Item = SourceId>) -> Self {
        Self(sources.into_iter().collect())
    }

    /// `id` as a registered source, or `None` when no source here declares
    /// it (a source whose credentials this process lacks).
    fn parse(&self, id: &str) -> Option<SourceId> {
        self.0.iter().copied().find(|source| source.as_str() == id)
    }
}

/// The unregistered sources already logged by this process.
static LOGGED_UNREGISTERED: std::sync::Mutex<BTreeSet<String>> =
    std::sync::Mutex::new(BTreeSet::new());

/// Logs, once per process for each, the stored sources this process has no
/// handler for: their rows are left out of its catalog.
fn log_unregistered(unregistered: &BTreeSet<String>) {
    let mut logged = LOGGED_UNREGISTERED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let new: Vec<&str> = unregistered
        .iter()
        .filter(|id| logged.insert((*id).clone()))
        .map(String::as_str)
        .collect();
    if !new.is_empty() {
        tracing::warn!(
            sources = ?new,
            "the catalog names sources this process registers no handler for (no credentials); their rows are left out of its catalog"
        );
    }
}

/// The tables as `connection` sees them now, checked.
async fn load_tables(
    connection: &mut sqlx::PgConnection,
    known: &KnownSources,
) -> Result<CatalogTable, Report> {
    let sources = sqlx::query!(
        r#"SELECT id, status::text AS "status!", user_copy, status_since, status_set_by
           FROM sources ORDER BY id"#
    )
    .fetch_all(&mut *connection)
    .await
    .map_err(Report::new)?;
    let rows = sqlx::query!(
        r#"SELECT integration_id, source, source_app, status::text AS "status!", user_copy,
                  part_of, endpoints, status_since, status_set_by
           FROM integration_sources ORDER BY integration_id, source"#
    )
    .fetch_all(&mut *connection)
    .await
    .map_err(Report::new)?;
    let apps = sqlx::query!(
        "SELECT id, name, description, icon_url, set_at, set_by FROM integration_apps ORDER BY id"
    )
    .fetch_all(&mut *connection)
    .await
    .map_err(Report::new)?;
    let apps = apps
        .into_iter()
        .map(|row| {
            Ok(IntegrationApp {
                id: ConnectorId::parse(&row.id).map_err(Report::new)?,
                name: row.name,
                description: row.description,
                icon: row
                    .icon_url
                    .as_deref()
                    .map(Icon::parse)
                    .transpose()
                    .map_err(Report::new)?,
                set_at: row.set_at,
                set_by: row.set_by,
            })
        })
        .collect::<Result<Vec<_>, Report>>()?;

    // A source this process has no handler for is left out with its rows,
    // never a failed read: the seed names every source, a process builds
    // only those it has credentials for.
    let mut unregistered = BTreeSet::new();
    let mut known_or_skip = |id: &str| {
        let parsed = known.parse(id);
        if parsed.is_none() {
            unregistered.insert(id.to_owned());
        }
        parsed
    };
    let sources = sources
        .into_iter()
        .filter_map(|row| Some((known_or_skip(&row.id)?, row)))
        .map(|(source, row)| {
            Ok(SourceState {
                source,
                status: row.status.parse().map_err(Report::new)?,
                user_copy: row.user_copy,
                status_since: row.status_since,
                status_set_by: row.status_set_by,
            })
        })
        .collect::<Result<Vec<_>, Report>>()?;
    let rows = rows
        .into_iter()
        .filter_map(|row| Some((known_or_skip(&row.source)?, row)))
        .map(|(source, row)| {
            integration_row(
                source,
                DbRow {
                    integration_id: row.integration_id,
                    source_app: row.source_app,
                    status: row.status,
                    user_copy: row.user_copy,
                    part_of: row.part_of,
                    endpoints: row.endpoints,
                    status_since: row.status_since,
                    status_set_by: row.status_set_by,
                },
            )
        })
        .collect::<Result<Vec<_>, Report>>()?;
    if !unregistered.is_empty() {
        log_unregistered(&unregistered);
    }

    let table = CatalogTable::new(sources, rows)
        .map(|table| table.with_apps(apps))
        .inspect_err(|error| {
            tracing::error!(error = %error, "the catalog tables break the catalog's rules; fix them through the write path");
        })
        .map_err(Report::new)?;
    Ok(table)
}

impl CatalogStore for PgCatalogStore {
    async fn read(&self) -> Result<Arc<CatalogTable>, Report> {
        // Held across the read so concurrent misses make one query.
        let mut cached = self.cached.lock().await;
        if let Some((read_at, table)) = cached.as_ref()
            && read_at.elapsed() < self.ttl
        {
            return Ok(Arc::clone(table));
        }

        let table = Arc::new(self.read_tables().await?);
        if !self.ttl.is_zero() {
            *cached = Some((Instant::now(), Arc::clone(&table)));
        }
        Ok(table)
    }
}

/// An `integration_sources` row as stored.
struct DbRow {
    integration_id: String,
    source_app: String,
    status: String,
    user_copy: Option<String>,
    part_of: Option<String>,
    endpoints: serde_json::Value,
    status_since: DateTime<Utc>,
    status_set_by: String,
}

/// A stored row of registered `source` as the domain reads it. The table's
/// checks admit only valid values; a row that still fails fails the read,
/// loudly.
fn integration_row(source: SourceId, row: DbRow) -> Result<IntegrationRow, Report> {
    let endpoints: BTreeMap<String, String> =
        serde_json::from_value(row.endpoints).map_err(Report::new)?;
    let endpoints = endpoints
        .into_iter()
        .map(|(macro_name, source_name)| {
            Ok((
                EndpointName::parse(&macro_name).map_err(Report::new)?,
                source_name,
            ))
        })
        .collect::<Result<BTreeMap<_, _>, Report>>()?;
    Ok(IntegrationRow {
        integration: ConnectorId::parse(&row.integration_id).map_err(Report::new)?,
        source,
        source_app: SourceAppId::parse(&row.source_app).map_err(Report::new)?,
        status: row.status.parse().map_err(Report::new)?,
        user_copy: row.user_copy,
        part_of: row
            .part_of
            .as_deref()
            .map(ConnectorId::parse)
            .transpose()
            .map_err(Report::new)?,
        endpoints,
        status_since: row.status_since,
        status_set_by: row.status_set_by,
    })
}

/// The one writer of the tables: each change, and one history row per row
/// it touches, in one transaction, serialized with every other write on
/// one advisory lock; a checked change is refused ([`CatalogChanged`]) when
/// the tables differ from the ones it was checked against.
pub struct PgCatalogWriter {
    pool: PgPool,
    sources: KnownSources,
}

impl PgCatalogWriter {
    /// The tables in `pool`, for a process that registered `sources`.
    pub fn new(pool: PgPool, sources: impl IntoIterator<Item = SourceId>) -> Self {
        Self {
            pool,
            sources: KnownSources::new(sources),
        }
    }
}

#[async_trait::async_trait]
impl CatalogWriter for PgCatalogWriter {
    #[tracing::instrument(name = "connectors.catalog.write", skip_all, fields(kind = tracing::field::Empty, rows = tracing::field::Empty), err)]
    async fn write(
        &self,
        change: CatalogChange,
        checked: Option<&CatalogTable>,
        set_by: &str,
        reason: &str,
    ) -> Result<(), Report> {
        let mut transaction = self.pool.begin().await.map_err(Report::new)?;
        // One writer at a time, whatever it changes: catalog writes are
        // rare and admin-only. Each statement after the lock sees every
        // write committed before it, so the tables read here are the ones
        // this change lands on.
        sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended('connectors.catalog', 0))")
            .execute(&mut *transaction)
            .await
            .map_err(Report::new)?;
        if let Some(checked) = checked
            && load_tables(&mut transaction, &self.sources).await? != *checked
        {
            tracing::warn!("the catalog changed while a change was checked; refusing it");
            return Err(Report::new(CatalogChanged).into_dynamic());
        }
        match change {
            CatalogChange::SourceStatus {
                source,
                status,
                user_copy,
            } => {
                tracing::Span::current().record("kind", "source");
                write_source(&mut transaction, source, status, user_copy, set_by, reason).await?;
            }
            CatalogChange::Rows { rows, new_apps } => {
                let span = tracing::Span::current();
                span.record("kind", "integration");
                span.record("rows", rows.len());
                for app in new_apps {
                    add_app(&mut transaction, app, set_by, reason).await?;
                }
                write_rows(&mut transaction, rows, set_by, reason).await?;
            }
            CatalogChange::App(app) => {
                tracing::Span::current().record("kind", "app");
                write_app(&mut transaction, app, set_by, reason).await?;
            }
        }
        transaction.commit().await.map_err(Report::new)?;
        Ok(())
    }
}

async fn write_source(
    transaction: &mut sqlx::PgConnection,
    source: SourceId,
    status: ServingStatus,
    user_copy: Option<String>,
    set_by: &str,
    reason: &str,
) -> Result<(), Report> {
    let before = sqlx::query_scalar!(
        r#"SELECT to_jsonb(sources) AS "row!" FROM sources WHERE id = $1 FOR UPDATE"#,
        source.as_str()
    )
    .fetch_optional(&mut *transaction)
    .await
    .map_err(Report::new)?;

    let after = sqlx::query_scalar!(
        r#"INSERT INTO sources (id, status, user_copy, status_set_by)
           VALUES ($1, $2::text::serving_status, $3, $4)
           ON CONFLICT (id) DO UPDATE SET
               status = EXCLUDED.status,
               user_copy = EXCLUDED.user_copy,
               status_since = CASE WHEN sources.status = EXCLUDED.status
                                   THEN sources.status_since ELSE now() END,
               status_set_by = CASE WHEN sources.status = EXCLUDED.status
                                    THEN sources.status_set_by ELSE EXCLUDED.status_set_by END
           RETURNING to_jsonb(sources) AS "row!""#,
        source.as_str(),
        status.as_str(),
        user_copy,
        set_by,
    )
    .fetch_one(&mut *transaction)
    .await
    .map_err(Report::new)?;

    sqlx::query!(
        "INSERT INTO integration_catalog_history (set_by, reason, kind, source, before, after)
         VALUES ($1, $2, 'source', $3, $4, $5)",
        set_by,
        reason,
        source.as_str(),
        before,
        after,
    )
    .execute(&mut *transaction)
    .await
    .map_err(Report::new)?;
    Ok(())
}

async fn write_rows(
    transaction: &mut sqlx::PgConnection,
    rows: Vec<IntegrationRow>,
    set_by: &str,
    reason: &str,
) -> Result<(), Report> {
    // Lock every row of the integrations the change touches, in one order,
    // so two changes to one integration never interleave.
    let integrations: Vec<String> = rows
        .iter()
        .map(|row| row.integration.as_str().to_owned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    sqlx::query!(
        "SELECT integration_id FROM integration_sources
         WHERE integration_id = ANY($1)
         ORDER BY integration_id, source
         FOR UPDATE",
        &integrations,
    )
    .fetch_all(&mut *transaction)
    .await
    .map_err(Report::new)?;

    // In the order given: a move deprecates the old row before the new one
    // serves, which the one-serving-row index requires.
    for row in rows {
        let endpoints = serde_json::to_value(
            row.endpoints
                .iter()
                .map(|(name, source_name)| (name.as_str(), source_name.as_str()))
                .collect::<BTreeMap<_, _>>(),
        )
        .map_err(Report::new)?;
        let before = sqlx::query_scalar!(
            r#"SELECT to_jsonb(integration_sources) AS "row!" FROM integration_sources
               WHERE integration_id = $1 AND source = $2"#,
            row.integration.as_str(),
            row.source.as_str(),
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(Report::new)?;

        let after = sqlx::query_scalar!(
            r#"INSERT INTO integration_sources
                   (integration_id, source, source_app, status, user_copy, part_of, endpoints, status_set_by)
               VALUES ($1, $2, $3, $4::text::serving_status, $5, $6, $7, $8)
               ON CONFLICT (integration_id, source) DO UPDATE SET
                   source_app = EXCLUDED.source_app,
                   status = EXCLUDED.status,
                   user_copy = EXCLUDED.user_copy,
                   part_of = EXCLUDED.part_of,
                   endpoints = EXCLUDED.endpoints,
                   status_since = CASE WHEN integration_sources.status = EXCLUDED.status
                                       THEN integration_sources.status_since ELSE now() END,
                   status_set_by = CASE WHEN integration_sources.status = EXCLUDED.status
                                        THEN integration_sources.status_set_by ELSE EXCLUDED.status_set_by END
               RETURNING to_jsonb(integration_sources) AS "row!""#,
            row.integration.as_str(),
            row.source.as_str(),
            row.source_app.as_str(),
            row.status.as_str(),
            row.user_copy,
            row.part_of.as_ref().map(ConnectorId::as_str),
            endpoints,
            set_by,
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(Report::new)?;

        sqlx::query!(
            "INSERT INTO integration_catalog_history
                 (set_by, reason, kind, integration_id, source, before, after)
             VALUES ($1, $2, 'integration', $3, $4, $5, $6)",
            set_by,
            reason,
            row.integration.as_str(),
            row.source.as_str(),
            before,
            after,
        )
        .execute(&mut *transaction)
        .await
        .map_err(Report::new)?;
    }
    Ok(())
}

/// Insert an `integration_apps` row unless the integration has one, with its
/// history (kind `app`, no source) when it is inserted.
async fn add_app(
    transaction: &mut sqlx::PgConnection,
    app: IntegrationApp,
    set_by: &str,
    reason: &str,
) -> Result<(), Report> {
    let added = sqlx::query_scalar!(
        r#"INSERT INTO integration_apps (id, name, description, icon_url, set_by)
           VALUES ($1, $2, $3, $4, $5)
           ON CONFLICT (id) DO NOTHING
           RETURNING to_jsonb(integration_apps) - 'search' AS "row!""#,
        app.id.as_str(),
        app.name,
        app.description,
        app.icon.as_ref().map(Icon::as_str),
        set_by,
    )
    .fetch_optional(&mut *transaction)
    .await
    .map_err(Report::new)?;
    let Some(after) = added else {
        return Ok(());
    };

    sqlx::query!(
        "INSERT INTO integration_catalog_history
             (set_by, reason, kind, integration_id, after)
         VALUES ($1, $2, 'app', $3, $4)",
        set_by,
        reason,
        app.id.as_str(),
        after,
    )
    .execute(&mut *transaction)
    .await
    .map_err(Report::new)?;
    Ok(())
}

/// Insert or replace an `integration_apps` row, with its history (kind
/// `app`, no source). Its search vector is the table's to keep, never
/// recorded.
async fn write_app(
    transaction: &mut sqlx::PgConnection,
    app: IntegrationApp,
    set_by: &str,
    reason: &str,
) -> Result<(), Report> {
    let before = sqlx::query_scalar!(
        r#"SELECT to_jsonb(integration_apps) - 'search' AS "row!" FROM integration_apps
           WHERE id = $1 FOR UPDATE"#,
        app.id.as_str(),
    )
    .fetch_optional(&mut *transaction)
    .await
    .map_err(Report::new)?;

    let after = sqlx::query_scalar!(
        r#"INSERT INTO integration_apps (id, name, description, icon_url, set_by)
           VALUES ($1, $2, $3, $4, $5)
           ON CONFLICT (id) DO UPDATE SET
               name = EXCLUDED.name,
               description = EXCLUDED.description,
               icon_url = EXCLUDED.icon_url,
               set_at = now(),
               set_by = EXCLUDED.set_by
           RETURNING to_jsonb(integration_apps) - 'search' AS "row!""#,
        app.id.as_str(),
        app.name,
        app.description,
        app.icon.as_ref().map(Icon::as_str),
        set_by,
    )
    .fetch_one(&mut *transaction)
    .await
    .map_err(Report::new)?;

    sqlx::query!(
        "INSERT INTO integration_catalog_history
             (set_by, reason, kind, integration_id, before, after)
         VALUES ($1, $2, 'app', $3, $4, $5)",
        set_by,
        reason,
        app.id.as_str(),
        before,
        after,
    )
    .execute(&mut *transaction)
    .await
    .map_err(Report::new)?;
    Ok(())
}
