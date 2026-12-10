#[cfg(test)]
mod test;

use email_api_client_core::ports::FolderChangeReader;
use email_api_client_outbound::OutlookApiClientRepository;
use email_core::mailbox::reimport::{FolderReimportService, LinkOutcome, ReimportMode};
use email_outbound::mailbox_pg::PgMailboxSync;
use rootcause::{Report, report};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};
use uuid::Uuid;

use crate::core::{
    Concurrency, OutlookReimportRunner, SslMode, TargetRefusal, ValidatedPostgresTarget,
};

const APPLICATION_NAME: &str = "reimport_outlook_folders";
const LOCK_TIMEOUT: &str = "5s";
const STATEMENT_TIMEOUT: &str = "30s";

/// Raw environment values loaded once via `macro_env_var`.
#[derive(Default)]
pub(crate) struct RawEnvConfig {
    pub(crate) environment: Option<String>,
    pub(crate) database_url: Option<String>,
    pub(crate) link_ids: Option<String>,
    pub(crate) all_links: Option<String>,
    pub(crate) concurrency: Option<String>,
}

impl RawEnvConfig {
    pub(crate) fn load_from_env() -> Result<Self, TargetRefusal> {
        Ok(Self {
            environment: read_optional_env_var("ENVIRONMENT")?,
            database_url: read_optional_env_var("DATABASE_URL")?,
            link_ids: read_optional_env_var("LINK_IDS")?,
            all_links: read_optional_env_var("ALL_LINKS")?,
            concurrency: read_optional_env_var("CONCURRENCY")?,
        })
    }
}

fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Build `PgConnectOptions` explicitly without reading `.pgpass` or reparsing raw URLs.
///
/// Every query is bounded by one link; timeouts keep restarts from queueing behind long locks,
/// and dry-run mode additionally marks every session transaction read-only.
pub(crate) fn build_postgres_options(
    target: &ValidatedPostgresTarget,
    mode: ReimportMode,
) -> PgConnectOptions {
    let ssl_mode = match target.ssl_mode() {
        SslMode::Disable => PgSslMode::Disable,
        SslMode::Allow => PgSslMode::Allow,
        SslMode::Prefer => PgSslMode::Prefer,
        SslMode::Require => PgSslMode::Require,
        SslMode::VerifyCa => PgSslMode::VerifyCa,
        SslMode::VerifyFull => PgSslMode::VerifyFull,
    };

    let mut session_options = vec![
        ("lock_timeout", LOCK_TIMEOUT),
        ("statement_timeout", STATEMENT_TIMEOUT),
    ];
    if mode == ReimportMode::Verify {
        session_options.push(("default_transaction_read_only", "on"));
    }

    let mut options = PgConnectOptions::new_without_pgpass()
        .host(target.host())
        .port(target.port())
        .database(target.database())
        .ssl_mode(ssl_mode)
        .application_name(APPLICATION_NAME)
        .options(session_options);

    if let Some(username) = target.username() {
        options = options.username(username);
    }

    if let Some(password) = target.password() {
        options = options.password(password);
    }

    options
}

/// PostgreSQL + `FolderReimportService` adapter implementing [`OutlookReimportRunner`].
pub(crate) struct PgOutlookReimportRunner {
    service: FolderReimportService<PgMailboxSync>,
}

impl PgOutlookReimportRunner {
    pub(crate) async fn connect(
        target: &ValidatedPostgresTarget,
        concurrency: Concurrency,
        mode: ReimportMode,
    ) -> Result<Self, Report> {
        let options = build_postgres_options(target, mode);
        let max_connections =
            u32::try_from(concurrency.get().saturating_add(1)).unwrap_or(u32::MAX);
        let pool = PgPoolOptions::new()
            .min_connections(1)
            .max_connections(max_connections)
            .connect_with(options)
            .await
            .map_err(|_| {
                report!(
                    "could not connect to PostgreSQL at {}",
                    target.sanitized_display()
                )
            })?;

        let service = FolderReimportService::new(
            PgMailboxSync::new(pool, email_core::models::UserProvider::Outlook),
            <OutlookApiClientRepository as FolderChangeReader>::READER_REVISION,
        );

        Ok(Self { service })
    }
}

impl OutlookReimportRunner for PgOutlookReimportRunner {
    async fn resolve_links(&self, requested: Option<Vec<Uuid>>) -> Result<Vec<Uuid>, Report> {
        self.service
            .links(requested)
            .await
            .map_err(|err| report!("could not list Outlook links: {err}"))
    }

    async fn run_reimport(
        &self,
        links: Vec<Uuid>,
        concurrency: Concurrency,
        mode: ReimportMode,
    ) -> Vec<(Uuid, Result<LinkOutcome, Report>)> {
        self.service
            .run(links, concurrency.get(), mode)
            .await
            .into_iter()
            .map(|(link_id, result)| {
                (
                    link_id,
                    result.map_err(|err| Report::new(err).into_dynamic()),
                )
            })
            .collect()
    }
}

/// Tracing subscriber emitting only Outlook folder re-import diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so sqlx and other dependency crates
    // cannot emit credentials, URLs, or row data even under RUST_LOG=trace.
    let allowed_targets = filter_fn(|metadata| {
        let target = metadata.target();
        target == "reimport_outlook_folders"
            || target.starts_with("reimport_outlook_folders::")
            || target == "email_core::mailbox::reimport"
            || target.starts_with("email_core::mailbox::reimport::")
            || target == "email_core::mailbox::progress"
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(allowed_targets),
    )
}
