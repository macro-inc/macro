#[cfg(test)]
mod test;

use std::{ffi::OsString, path::Path, time::Duration};

use agent_session_core::{
    error::AgentSessionError,
    model::{AgentSessionId, AgentSessionLog, CreateAgentSessionParams},
    ports::{AgentSessionLogWriter, AgentSessionRepo, NoOpRealtime},
    service::LiveSessionLogWriter,
};
use agent_session_outbound::postgres::PgAgentSessionRepo;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use rootcause::{Report, report};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};
use url::{Host, Url};

use crate::core::{DEFAULT_LOCAL_DATABASE_URL, SessionSeeder};

const DEFAULT_POSTGRES_PORT: u16 = 5432;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Safety refusal returned before any database connection is attempted.
///
/// Variants deliberately omit raw URLs, credentials, and environment values so
/// refusal diagnostics can never leak secrets.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum TargetRefusal {
    #[error("unset {name:?} before running seed_jsonl against a local database")]
    AmbientOverride { name: String },
    #[error("DATABASE_URL is not valid UTF-8")]
    InvalidDatabaseUrlEnv,
    #[error("database URL must not be empty or contain NUL bytes or surrounding whitespace")]
    InvalidUrlSyntax,
    #[error("database URL must use the postgres:// or postgresql:// scheme")]
    UnsupportedScheme,
    #[error(
        "refusing non-loopback PostgreSQL host; seed_jsonl targets local loopback databases only (localhost, 127.0.0.0/8, ::1)"
    )]
    NonLoopbackHost,
    #[error(
        "database URL has unsupported or missing connection fields (expected username, non-zero port, single database path, optional sslmode=disable|prefer, and no fragment)"
    )]
    UnsupportedConnectionFields,
    #[error("database URL has invalid percent-encoding or NUL byte in credentials or database")]
    InvalidEncodedField,
}

/// Validated local loopback PostgreSQL connection target.
pub(crate) struct LocalDatabaseTarget {
    options: PgConnectOptions,
    host: String,
    port: u16,
    database: String,
}

impl LocalDatabaseTarget {
    pub(crate) fn host(&self) -> &str {
        &self.host
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn database(&self) -> &str {
        &self.database
    }

    pub(crate) fn into_options(self) -> PgConnectOptions {
        self.options
    }
}

/// Enforce local-only target safety: reject ambient `PG*` / `LOG_SENSITIVE_BODIES`
/// overrides and validate that the selected database URL points strictly to a
/// loopback PostgreSQL instance.
pub(crate) fn resolve_local_database(
    cli_database_url: Option<&str>,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<LocalDatabaseTarget, TargetRefusal> {
    let mut env_database_url: Option<OsString> = None;

    for (key, value) in env {
        let key_name = key.to_string_lossy();
        if key_name.starts_with("PG") || key_name == "LOG_SENSITIVE_BODIES" {
            return Err(TargetRefusal::AmbientOverride {
                name: key_name.into_owned(),
            });
        }
        if key == "DATABASE_URL" {
            env_database_url = Some(value);
        }
    }

    if let Some(cli_url) = cli_database_url {
        return parse_local_database_options(cli_url);
    }

    match env_database_url {
        Some(raw) => {
            let url = raw
                .into_string()
                .map_err(|_| TargetRefusal::InvalidDatabaseUrlEnv)?;
            parse_local_database_options(&url)
        }
        None => parse_local_database_options(DEFAULT_LOCAL_DATABASE_URL),
    }
}

/// Parse and validate a PostgreSQL URL, allowing only loopback TCP hosts and
/// safe local connection parameters.
pub(crate) fn parse_local_database_options(
    raw: &str,
) -> Result<LocalDatabaseTarget, TargetRefusal> {
    if raw.is_empty() || raw.contains('\0') || raw != raw.trim() {
        return Err(TargetRefusal::InvalidUrlSyntax);
    }

    let url = Url::parse(raw).map_err(|_| TargetRefusal::UnsupportedScheme)?;
    if !matches!(url.scheme(), "postgres" | "postgresql") {
        return Err(TargetRefusal::UnsupportedScheme);
    }

    if url
        .host_str()
        .is_some_and(|host| host.contains('%') || host.contains(','))
    {
        return Err(TargetRefusal::NonLoopbackHost);
    }

    let host = match url.host() {
        Some(Host::Domain(domain)) if domain.eq_ignore_ascii_case("localhost") => {
            "localhost".to_owned()
        }
        Some(Host::Domain(domain)) => match domain.parse::<std::net::Ipv4Addr>() {
            Ok(addr) if addr.is_loopback() => addr.to_string(),
            _ => return Err(TargetRefusal::NonLoopbackHost),
        },
        Some(Host::Ipv4(addr)) if addr.is_loopback() => addr.to_string(),
        Some(Host::Ipv6(addr)) if addr.is_loopback() => addr.to_string(),
        _ => return Err(TargetRefusal::NonLoopbackHost),
    };

    if url.fragment().is_some() || url.username().is_empty() {
        return Err(TargetRefusal::UnsupportedConnectionFields);
    }

    let port = match url.port() {
        Some(0) => return Err(TargetRefusal::UnsupportedConnectionFields),
        Some(port) => port,
        None => DEFAULT_POSTGRES_PORT,
    };

    let Some(raw_database) = url
        .path()
        .strip_prefix('/')
        .filter(|db| !db.is_empty() && !db.contains('/'))
    else {
        return Err(TargetRefusal::UnsupportedConnectionFields);
    };

    let ssl_mode = parse_local_ssl_mode(&url)?;

    let username = decode_no_nul(url.username())?;
    let database = decode_no_nul(raw_database)?;
    if username.is_empty() || database.is_empty() {
        return Err(TargetRefusal::UnsupportedConnectionFields);
    }

    let password = match url.password() {
        Some(raw_password) => Some(decode_no_nul(raw_password)?),
        None => None,
    };

    // Build options explicitly so SQLx never re-parses the URL or reads pgpass,
    // and ambient PG* variables have already been rejected above.
    let mut options = PgConnectOptions::new_without_pgpass()
        .host(&host)
        .port(port)
        .username(&username)
        .database(&database)
        .ssl_mode(ssl_mode)
        .application_name("seed_jsonl");
    if let Some(password) = password {
        options = options.password(&password);
    }

    Ok(LocalDatabaseTarget {
        options,
        host,
        port,
        database,
    })
}

fn parse_local_ssl_mode(url: &Url) -> Result<PgSslMode, TargetRefusal> {
    let Some(raw_query) = url.query() else {
        return Ok(PgSslMode::Prefer);
    };
    if raw_query.is_empty() {
        return Err(TargetRefusal::UnsupportedConnectionFields);
    }

    let mut ssl_mode = None;
    for (key, value) in url.query_pairs() {
        if key != "sslmode" || ssl_mode.is_some() {
            return Err(TargetRefusal::UnsupportedConnectionFields);
        }
        ssl_mode = Some(match value.as_ref() {
            "disable" => PgSslMode::Disable,
            "prefer" => PgSslMode::Prefer,
            _ => return Err(TargetRefusal::UnsupportedConnectionFields),
        });
    }

    ssl_mode.ok_or(TargetRefusal::UnsupportedConnectionFields)
}

fn decode_no_nul(encoded: &str) -> Result<String, TargetRefusal> {
    let decoded = urlencoding::decode(encoded).map_err(|_| TargetRefusal::InvalidEncodedField)?;
    if decoded.contains('\0') {
        return Err(TargetRefusal::InvalidEncodedField);
    }
    Ok(decoded.into_owned())
}

/// Read a JSONL recording file from disk.
pub(crate) fn read_recording_file(path: &Path) -> Result<String, Report> {
    std::fs::read_to_string(path)
        .map_err(|error| report!("failed to read recording {}: {error}", path.display()))
}

/// Postgres-backed [`SessionSeeder`] using [`LiveSessionLogWriter`] with
/// [`NoOpRealtime`] so long recordings fold linearly without live fan-out.
pub(crate) struct PgSessionSeeder {
    repo: PgAgentSessionRepo<PgBotsRepo>,
    logs: LiveSessionLogWriter<PgAgentSessionRepo<PgBotsRepo>, NoOpRealtime>,
}

impl SessionSeeder for PgSessionSeeder {
    async fn create_session(
        &self,
        params: CreateAgentSessionParams,
    ) -> Result<AgentSessionId, AgentSessionError> {
        let session = AgentSessionRepo::create(&self.repo, params).await?;
        Ok(session.id)
    }

    async fn append_entry(&mut self, entry: AgentSessionLog) -> Result<(), AgentSessionError> {
        AgentSessionLogWriter::append(&mut self.logs, entry).await?;
        Ok(())
    }
}

/// Connect to the validated local Postgres target without exposing credentials
/// in diagnostics.
#[tracing::instrument(
    name = "seed_jsonl.connect",
    skip_all,
    fields(host = target.host(), port = target.port(), database = target.database())
)]
pub(crate) async fn connect(target: LocalDatabaseTarget) -> Result<PgSessionSeeder, Report> {
    let host = target.host().to_owned();
    let port = target.port();
    let database = target.database().to_owned();
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(CONNECT_TIMEOUT)
        .connect_with(target.into_options())
        .await
        .map_err(|error| report!("failed to connect to {host}:{port}/{database}: {error}"))?;

    let repo = PgAgentSessionRepo::new(
        pool.clone(),
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool))),
    );
    let logs = LiveSessionLogWriter::new(repo.clone(), NoOpRealtime);
    Ok(PgSessionSeeder { repo, logs })
}

/// Build the CLI's stderr tracing subscriber, scoped strictly to `seed_jsonl`
/// targets so `RUST_LOG` cannot enable credential or SQL parameter tracing.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "seed_jsonl" || target.starts_with("seed_jsonl::")
    });
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
