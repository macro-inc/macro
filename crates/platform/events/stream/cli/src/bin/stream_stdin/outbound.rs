#[cfg(test)]
mod test;

use redis::{ConnectionAddr, ConnectionInfo, IntoConnectionInfo, RedisConnectionInfo};
use rootcause::{Report, report};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
use stream_core::{ItemId, StreamId, StreamRepo};
use stream_outbound::redis_pg::RedisPostgresStreamRepo;
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};

use crate::core::{
    LocalSslMode, StreamSink, TargetRefusal, ValidatedPostgresTarget, ValidatedRedisTarget,
};

const APPLICATION_NAME: &str = "stream_stdin";

/// Read an optional environment variable via `macro_env_var` without echoing values.
pub(crate) fn read_optional_env_var(name: &'static str) -> Result<Option<String>, TargetRefusal> {
    macro_env_var::optional_read_env_var(name).map_err(|_| TargetRefusal::NonUtf8EnvVar { name })
}

/// Build a `redis::ConnectionInfo` directly from validated loopback parameters.
pub(crate) fn build_redis_connection_info(
    target: &ValidatedRedisTarget,
) -> Result<ConnectionInfo, Report> {
    let addr = if target.tls() {
        ConnectionAddr::TcpTls {
            host: target.host().to_owned(),
            port: target.port(),
            insecure: false,
            tls_params: None,
        }
    } else {
        ConnectionAddr::Tcp(target.host().to_owned(), target.port())
    };

    let mut redis_settings = RedisConnectionInfo::default().set_db(target.db());
    if let Some(username) = target.username() {
        redis_settings = redis_settings.set_username(username);
    }
    if let Some(password) = target.password() {
        redis_settings = redis_settings.set_password(password);
    }

    let info = addr
        .into_connection_info()
        .map_err(|_| report!("could not construct local Redis connection settings"))?
        .set_redis_settings(redis_settings);

    Ok(info)
}

/// Build `PgConnectOptions` explicitly without reading `.pgpass` or reparsing raw URLs.
pub(crate) fn build_postgres_options(target: &ValidatedPostgresTarget) -> PgConnectOptions {
    let mut options = PgConnectOptions::new_without_pgpass()
        .host(target.host())
        .port(target.port())
        .database(target.database())
        .application_name(APPLICATION_NAME);

    if let Some(username) = target.username() {
        options = options.username(username);
    }

    if let Some(password) = target.password() {
        options = options.password(password);
    }

    if let Some(ssl_mode) = target.ssl_mode() {
        let mode = match ssl_mode {
            LocalSslMode::Disable => PgSslMode::Disable,
            LocalSslMode::Allow => PgSslMode::Allow,
            LocalSslMode::Prefer => PgSslMode::Prefer,
            LocalSslMode::Require => PgSslMode::Require,
        };
        options = options.ssl_mode(mode);
    }

    options
}

/// Concrete Redis + PostgreSQL adapter implementing [`StreamSink`].
pub(crate) struct RedisPostgresSink {
    repo: RedisPostgresStreamRepo,
}

impl RedisPostgresSink {
    pub(crate) async fn connect(
        redis_target: &ValidatedRedisTarget,
        postgres_target: &ValidatedPostgresTarget,
    ) -> Result<Self, Report> {
        let redis_info = build_redis_connection_info(redis_target)?;
        let client = redis::Client::open(redis_info)
            .map_err(|_| report!("could not initialize local Redis client"))?;

        let pg_options = build_postgres_options(postgres_target);
        let pool = PgPoolOptions::new()
            .min_connections(1)
            .max_connections(2)
            .connect_with(pg_options)
            .await
            .map_err(|_| report!("could not connect to local PostgreSQL"))?;

        Ok(Self {
            repo: RedisPostgresStreamRepo::new(client, pool),
        })
    }
}

impl StreamSink for RedisPostgresSink {
    async fn cleanup(&self, id: &StreamId) -> Result<(), Report> {
        self.repo
            .cleanup_stream(id)
            .await
            .map_err(|_| report!("could not clean up local stream"))
    }

    async fn append(&self, id: &StreamId, payload: serde_json::Value) -> Result<ItemId, Report> {
        self.repo
            .append(id, payload)
            .await
            .map_err(|_| report!("could not append line to local stream"))
    }
}

/// Tracing subscriber writing only `stream_stdin` diagnostics to stderr.
pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Restrict targets independently of RUST_LOG so transport crates cannot leak
    // raw URLs, credentials, or payloads even under RUST_LOG=trace.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "stream_stdin" || target.starts_with("stream_stdin::")
    });
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
