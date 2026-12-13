#[cfg(test)]
mod test;

use std::{
    fs::{File, OpenOptions},
    io::{BufRead as _, BufReader, Write as _},
    net::IpAddr,
    num::NonZeroU16,
    os::unix::fs::OpenOptionsExt as _,
    path::{Path, PathBuf},
    time::Duration,
};

use rootcause::{Report, bail, report};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, filter::filter_fn, fmt::MakeWriter, layer::SubscriberExt as _,
};
use uuid::Uuid;

use crate::{
    core::{BatchWrites, NamePages, NameRules, NameWriter, PlanSink, PlannedChange, StoredName},
    inbound::{Deployment, Mode},
};

const APPLICATION_NAME: &str = "crm_reresolve_company_names";
const REPLICA_SUFFIX: &str = "-read-replica";
const TUNNEL_HOST: &str = "127.0.0.1";
const POSTGRES_PORT: u16 = 5432;
/// A dry run's session cannot write, on the replica or anywhere else.
pub(crate) const DRY_RUN_SESSION: [(&str, &str); 2] = [
    ("default_transaction_read_only", "on"),
    ("statement_timeout", "60s"),
];
/// A write batch waits on no row lock for long and never runs away.
const EXECUTE_SESSION: [(&str, &str); 2] = [("lock_timeout", "2s"), ("statement_timeout", "60s")];
/// How long a database call waits for a connection: room for a TLS
/// handshake through a port forward, and a prompt stop on a dead one.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(30);
const PLAN_FILE_MODE: u32 = 0o600;
/// The only log targets a run prints. The website fetcher logs URLs, which
/// name domains, so its events and spans stay out.
const LOG_TARGETS: &[&str] = &[APPLICATION_NAME, "crm_outbound::unfurl_resolver"];

/// Where a run connects, which the confirmation and the logs name.
pub(crate) struct DatabaseTarget {
    pub(crate) host: String,
    pub(crate) options: PgConnectOptions,
    pub(crate) tunnel: Option<String>,
}

/// The deployment's read replica for a dry run, its primary for `--execute`,
/// from the URL in its Secrets Manager secret.
#[tracing::instrument(name = "crm_reresolve_company_names.load_target", skip_all, fields(env = ?env, mode = ?mode))]
pub(crate) async fn database_target(
    env: Deployment,
    mode: Mode,
    tunnel_port: Option<NonZeroU16>,
) -> Result<DatabaseTarget, Report> {
    let instance = env.instance();
    let aws = macro_db_operator::aws_config()
        .await
        .map_err(|error| report!("{error:#}"))?
        .ok_or_else(|| report!("AWS endpoint overrides are unsupported"))?;
    let secret = macro_db_operator::secret(&aws_sdk_secretsmanager::Client::new(&aws), instance)
        .await
        .map_err(|error| report!("{error:#}"))?;
    let options = macro_db_operator::database_options(instance, &secret)
        .map_err(|error| report!("{error:#}"))?;
    let host = match mode {
        Mode::DryRun => replica_host(instance, options.get_host())?,
        Mode::Execute => options.get_host().to_owned(),
    };
    if let Some(port) = tunnel_port {
        let addresses = tokio::net::lookup_host((host.as_str(), port.get()))
            .await
            .map_err(|_| report!("could not resolve {host}"))?;
        ensure_tunnel(&host, addresses.map(|address| address.ip()))?;
    }
    let options = with_session(
        options
            .host(&host)
            .port(tunnel_port.map_or(POSTGRES_PORT, NonZeroU16::get))
            .application_name(APPLICATION_NAME),
        mode,
    );
    Ok(DatabaseTarget {
        host,
        options,
        tunnel: tunnel_port.map(|port| format!("{TUNNEL_HOST}:{port}")),
    })
}

/// The replica of a primary named `{instance}.{cluster}.…`, which
/// `macro_db_operator::database_options` has already checked.
pub(crate) fn replica_host(instance: &str, primary: &str) -> Result<String, Report> {
    let Some(rest) = primary
        .strip_prefix(instance)
        .and_then(|rest| rest.strip_prefix('.'))
    else {
        bail!("database secret does not name the {instance} primary");
    };
    Ok(format!("{instance}{REPLICA_SUFFIX}.{rest}"))
}

/// A tunnelled run keeps the RDS hostname so the certificate is verified in
/// full; the operator maps that name to loopback for the run, so it reaches
/// the port forward. Any other address is refused rather than dialled.
pub(crate) fn ensure_tunnel(
    host: &str,
    addresses: impl IntoIterator<Item = IpAddr>,
) -> Result<(), Report> {
    let mut addresses = addresses.into_iter().peekable();
    if addresses.peek().is_none() || !addresses.all(|address| address.is_loopback()) {
        bail!("--tunnel-port needs {host} mapped to {TUNNEL_HOST} for this run (see the runbook)");
    }
    Ok(())
}

pub(crate) fn with_session(options: PgConnectOptions, mode: Mode) -> PgConnectOptions {
    match mode {
        Mode::DryRun => options.options(DRY_RUN_SESSION),
        Mode::Execute => options.options(EXECUTE_SESSION),
    }
}

/// A run keeps its connections until it ends. A port forward may not open a
/// new connection while a run goes on, so a pool that retires connections
/// for their age or idleness (sqlx does after 30 and 10 minutes by default)
/// stops a tunnelled run part way. A connection that fails a ping is still
/// replaced, and the call that needs it fails when no replacement opens
/// within [`ACQUIRE_TIMEOUT`].
#[tracing::instrument(name = "crm_reresolve_company_names.connect", skip_all)]
pub(crate) async fn connect(options: PgConnectOptions) -> Result<PgPool, Report> {
    PgPoolOptions::new()
        .min_connections(1)
        .max_connections(2)
        .max_lifetime(None)
        .idle_timeout(None)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect_with(options)
        .await
        .map_err(|_| report!("could not connect to the selected database"))
}

/// Refuses a dry-run connection that reached a primary: a dry run reads the
/// replica, whatever a port forward points at.
#[tracing::instrument(name = "crm_reresolve_company_names.ensure_replica", skip_all)]
pub(crate) async fn ensure_replica(pool: &PgPool) -> Result<(), Report> {
    let in_recovery = sqlx::query_scalar!(r#"SELECT pg_is_in_recovery() AS "in_recovery!""#)
        .fetch_one(pool)
        .await
        .map_err(|_| report!("could not ask the database whether it is a replica"))?;
    if !in_recovery {
        bail!("a dry run must read a read replica, and this database is a primary");
    }
    Ok(())
}

/// Reads stored names from MacroDB.
pub(crate) struct PgNamePages {
    pool: PgPool,
}

impl PgNamePages {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl NamePages for PgNamePages {
    #[tracing::instrument(name = "crm_reresolve_company_names.page", skip(self), fields(rows = tracing::field::Empty))]
    async fn page(&self, after: Option<Uuid>, limit: u16) -> Result<Vec<StoredName>, Report> {
        // Directory ids are random UUIDs, all after the nil one.
        let after = after.unwrap_or_else(Uuid::nil);
        let rows = sqlx::query_file!(
            "src/bin/crm_reresolve_company_names/outbound/name_page.sql",
            after,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .inspect_err(|error| tracing::error!(error = ?error, "page query failed"))
        .map_err(|_| report!("could not read a page of directory names"))?;
        tracing::Span::current().record("rows", rows.len());
        Ok(rows
            .into_iter()
            .map(|row| StoredName {
                directory_id: row.id,
                domain: row.domain,
                name: row.name,
            })
            .collect())
    }
}

/// The rules the website resolver applies to a site's own name.
pub(crate) struct ResolverRules;

impl NameRules for ResolverRules {
    fn refuses(&self, domain: &str, name: &str) -> bool {
        crm_outbound::unfurl_resolver::refuses_company_name(domain, name)
    }
}

/// Stores planned names in MacroDB, one transaction per batch.
pub(crate) struct PgNameWriter {
    pool: PgPool,
}

impl PgNameWriter {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl NameWriter for PgNameWriter {
    #[tracing::instrument(name = "crm_reresolve_company_names.apply", skip_all, fields(rows = changes.len(), renamed = tracing::field::Empty, cleared = tracing::field::Empty))]
    async fn apply(&self, changes: &[PlannedChange]) -> Result<BatchWrites, Report> {
        let ids: Vec<Uuid> = changes.iter().map(|change| change.directory_id).collect();
        let domains: Vec<String> = changes.iter().map(|change| change.domain.clone()).collect();
        let old_names: Vec<String> = changes
            .iter()
            .map(|change| change.old_name.clone())
            .collect();
        let new_names: Vec<Option<String>> = changes
            .iter()
            .map(|change| change.new_name.clone())
            .collect();
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|_| report!("could not start a write transaction"))?;
        let rows = sqlx::query_file!(
            "src/bin/crm_reresolve_company_names/outbound/apply_names.sql",
            &ids,
            &domains,
            &old_names,
            &new_names as &[Option<String>],
        )
        .fetch_all(&mut *transaction)
        .await
        .inspect_err(|error| tracing::error!(error = ?error, "batch write failed"))
        .map_err(|_| report!("could not store a batch of names"))?;
        transaction
            .commit()
            .await
            .map_err(|_| report!("could not commit a batch of names"))?;
        let cleared = rows.iter().filter(|row| row.cleared).count();
        let written = BatchWrites {
            renamed: u64::try_from(rows.len() - cleared).unwrap_or(u64::MAX),
            cleared: u64::try_from(cleared).unwrap_or(u64::MAX),
        };
        let span = tracing::Span::current();
        span.record("renamed", written.renamed);
        span.record("cleared", written.cleared);
        Ok(written)
    }
}

/// A new plan file: one JSON object per line, readable by its owner only.
/// It holds company names and domains, so it never goes in a checkout. Rows
/// wait in memory until their page is done, so the file only ever holds
/// whole pages.
pub(crate) struct PlanFile {
    file: File,
    page: Vec<u8>,
}

impl PlanFile {
    /// Refuses a plan path that [`PlanFile::create`] would refuse, before a
    /// run does any other work.
    pub(crate) fn check(path: &Path) -> Result<(), Report> {
        refuse_checkout(path)?;
        if path.exists() {
            bail!(
                "the plan file {} already exists; pick a new one",
                path.display()
            );
        }
        Ok(())
    }

    /// A new plan file at `path`, which must lie outside any git checkout.
    pub(crate) fn create(path: &Path) -> Result<Self, Report> {
        refuse_checkout(path)?;
        Self::create_anywhere(path)
    }

    fn create_anywhere(path: &Path) -> Result<Self, Report> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PLAN_FILE_MODE)
            .open(path)
            .map_err(|_| report!("could not create a new plan file at {}", path.display()))?;
        Ok(Self {
            file,
            page: Vec::new(),
        })
    }
}

impl PlanSink for PlanFile {
    fn record(&mut self, change: &PlannedChange) -> Result<(), Report> {
        serde_json::to_writer(&mut self.page, change)
            .map_err(|_| report!("could not write a plan row"))?;
        self.page.push(b'\n');
        Ok(())
    }

    fn page_done(&mut self) -> Result<(), Report> {
        self.file
            .write_all(&self.page)
            .and_then(|()| self.file.sync_data())
            .map_err(|_| report!("could not save the plan file"))?;
        self.page.clear();
        Ok(())
    }
}

/// Every row of the plan files at `paths`, in file order.
pub(crate) fn read_plans(paths: &[PathBuf]) -> Result<Vec<PlannedChange>, Report> {
    let mut changes = Vec::new();
    for path in paths {
        let file = File::open(path)
            .map_err(|_| report!("could not open the plan file {}", path.display()))?;
        for (index, line) in BufReader::new(file).lines().enumerate() {
            let line =
                line.map_err(|_| report!("could not read the plan file {}", path.display()))?;
            if line.trim().is_empty() {
                continue;
            }
            let change = serde_json::from_str(&line).map_err(|_| {
                report!("line {} of {} is not a plan row", index + 1, path.display())
            })?;
            changes.push(change);
        }
    }
    Ok(changes)
}

/// Refuses a plan path inside a git checkout, whose files can be committed.
fn refuse_checkout(path: &Path) -> Result<(), Report> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let directory = parent
        .canonicalize()
        .map_err(|_| report!("the plan file's directory {} must exist", parent.display()))?;
    if let Some(checkout) = directory
        .ancestors()
        .find(|ancestor| ancestor.join(".git").exists())
    {
        bail!(
            "write the plan outside the git checkout {}: it holds company names",
            checkout.display()
        );
    }
    Ok(())
}

/// Logs this CLI's events at `RUST_LOG` (default info) to `diagnostics`.
/// The target filter is global, not per layer: a per-layer filter drops the
/// event after each of sqlx's `log` checks.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    tracing_subscriber::registry()
        .with(filter_fn(|metadata| {
            let target = metadata.target();
            LOG_TARGETS.iter().any(|allowed| {
                target == *allowed
                    || target
                        .strip_prefix(allowed)
                        .is_some_and(|rest| rest.starts_with("::"))
            })
        }))
        .with(operator_filter)
        .with(tracing_subscriber::fmt::layer().with_writer(diagnostics))
}
