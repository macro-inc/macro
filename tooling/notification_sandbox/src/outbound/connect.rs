//! Explicit loopback PostgreSQL and Redis connection builders without secret echo.

use std::time::Duration;

use redis::{ConnectionAddr, ConnectionInfo, IntoConnectionInfo, RedisConnectionInfo};
use rootcause::{Report, report};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};

use crate::core::target::{LocalSslMode, ValidatedPostgresTarget, ValidatedRedisTarget};

const APPLICATION_NAME: &str = "notification_sandbox";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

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

/// Connect to the validated local PostgreSQL target without echoing credentials.
pub(crate) async fn connect_postgres(target: &ValidatedPostgresTarget) -> Result<PgPool, Report> {
    let options = build_postgres_options(target);
    PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(CONNECT_TIMEOUT)
        .connect_with(options)
        .await
        .map_err(|_| {
            report!(
                "could not connect to local PostgreSQL at {}:{}/{}",
                target.host(),
                target.port(),
                target.database()
            )
        })
}

/// Connect to the validated local Redis target without echoing credentials.
pub(crate) async fn connect_redis(
    target: &ValidatedRedisTarget,
) -> Result<redis::aio::MultiplexedConnection, Report> {
    let info = build_redis_connection_info(target)?;
    let client = redis::Client::open(info)
        .map_err(|_| report!("could not initialize local Redis client"))?;
    client
        .get_multiplexed_async_connection()
        .await
        .map_err(|_| {
            report!(
                "could not connect to local Redis at {}:{}/{}",
                target.host(),
                target.port(),
                target.db()
            )
        })
}
