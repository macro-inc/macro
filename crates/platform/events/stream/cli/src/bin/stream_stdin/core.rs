#[cfg(test)]
mod test;

use std::{ffi::OsString, fmt, future::Future, io::BufRead, net::Ipv4Addr};

use entity_kind::EntityType;
use rootcause::{Report, report};
use serde::Serialize;
use stream_core::{ItemId, StreamId};
use thiserror::Error;
use url::{Host, Url};

pub(crate) const DEFAULT_ENTITY_TYPE: EntityType = EntityType::Channel;
pub(crate) const DEFAULT_ENTITY_ID: &str = "019467c2-49d0-7d99-b0b9-d535811a337d";
pub(crate) const DEFAULT_STREAM_ID: &str = "stdin";
pub(crate) const DEFAULT_REDIS_URL: &str = "redis://127.0.0.1:6379";
pub(crate) const DEFAULT_DATABASE_URL: &str = "postgres://localhost/macrodb";

const DEFAULT_REDIS_PORT: u16 = 6379;
const DEFAULT_POSTGRES_PORT: u16 = 5432;

/// Optional URL values resolved from fallback environment variables.
#[derive(Default)]
pub(crate) struct EnvUrls {
    pub(crate) redis_url: Option<String>,
    pub(crate) dburl: Option<String>,
    pub(crate) database_url: Option<String>,
}

/// Raw Redis and PostgreSQL URL strings selected before loopback validation.
pub(crate) struct ResolvedTargetUrls {
    pub(crate) redis_url: String,
    pub(crate) database_url: String,
}

/// Supported `sslmode` values for local loopback PostgreSQL connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalSslMode {
    Disable,
    Allow,
    Prefer,
    Require,
}

/// Validated local-only Redis connection parameters.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ValidatedRedisTarget {
    host: String,
    port: u16,
    tls: bool,
    db: i64,
    username: Option<String>,
    password: Option<String>,
}

impl ValidatedRedisTarget {
    pub(crate) fn host(&self) -> &str {
        &self.host
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn tls(&self) -> bool {
        self.tls
    }

    pub(crate) fn db(&self) -> i64 {
        self.db
    }

    pub(crate) fn username(&self) -> Option<&str> {
        self.username.as_deref()
    }

    pub(crate) fn password(&self) -> Option<&str> {
        self.password.as_deref()
    }
}

impl fmt::Debug for ValidatedRedisTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValidatedRedisTarget")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("tls", &self.tls)
            .field("db", &self.db)
            .field("has_username", &self.username.is_some())
            .field("has_password", &self.password.is_some())
            .finish()
    }
}

/// Validated local-only PostgreSQL connection parameters.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ValidatedPostgresTarget {
    host: String,
    port: u16,
    database: String,
    username: Option<String>,
    password: Option<String>,
    ssl_mode: Option<LocalSslMode>,
}

impl ValidatedPostgresTarget {
    pub(crate) fn host(&self) -> &str {
        &self.host
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn database(&self) -> &str {
        &self.database
    }

    pub(crate) fn username(&self) -> Option<&str> {
        self.username.as_deref()
    }

    pub(crate) fn password(&self) -> Option<&str> {
        self.password.as_deref()
    }

    pub(crate) fn ssl_mode(&self) -> Option<LocalSslMode> {
        self.ssl_mode
    }
}

impl fmt::Debug for ValidatedPostgresTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValidatedPostgresTarget")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("database", &self.database)
            .field("has_username", &self.username.is_some())
            .field("has_password", &self.password.is_some())
            .field("ssl_mode", &self.ssl_mode)
            .finish()
    }
}

/// Refusal reasons that abort before connecting to Redis or PostgreSQL.
///
/// Messages must never echo raw URLs, credentials, or environment variable values.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum TargetRefusal {
    #[error("pass --yes with --cleanup because stdin carries stream lines")]
    CleanupRequiresYes,
    #[error("unset {name:?} before running stream_stdin")]
    AmbientOverride { name: String },
    #[error("environment variable {name:?} is not valid UTF-8")]
    NonUtf8EnvVar { name: &'static str },
    #[error("Redis URL {reason}")]
    InvalidRedisUrl { reason: &'static str },
    #[error("PostgreSQL URL {reason}")]
    InvalidPostgresUrl { reason: &'static str },
}

/// Outbound port for appending stdin lines and optionally cleaning up a stream.
pub(crate) trait StreamSink {
    fn cleanup(&self, id: &StreamId) -> impl Future<Output = Result<(), Report>> + Send;
    fn append(
        &self,
        id: &StreamId,
        payload: serde_json::Value,
    ) -> impl Future<Output = Result<ItemId, Report>> + Send;
}

/// Summary rendered on stdout after stdin reaches EOF.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct StreamSummary {
    pub(crate) stream: String,
    pub(crate) entity_type: EntityType,
    pub(crate) entity_id: String,
    pub(crate) stream_id: String,
    pub(crate) cleaned_up: bool,
    pub(crate) appended_lines: usize,
    pub(crate) skipped_empty_lines: usize,
}

/// Resolve raw target URLs using explicit CLI precedence over environment fallbacks.
pub(crate) fn resolve_raw_target_urls(
    cli_redis_url: Option<&str>,
    cli_database_url: Option<&str>,
    env_urls: &EnvUrls,
) -> ResolvedTargetUrls {
    let redis_url = cli_redis_url
        .or(env_urls.redis_url.as_deref())
        .or(env_urls.dburl.as_deref())
        .unwrap_or(DEFAULT_REDIS_URL)
        .to_owned();

    let database_url = cli_database_url
        .or(env_urls.database_url.as_deref())
        .unwrap_or(DEFAULT_DATABASE_URL)
        .to_owned();

    ResolvedTargetUrls {
        redis_url,
        database_url,
    }
}

/// Refuse ambient `PG*` and `LOG_SENSITIVE_BODIES` environment variables before connecting.
pub(crate) fn validate_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
) -> Result<(), TargetRefusal> {
    for key in keys {
        let name = key.to_string_lossy();
        if name.starts_with("PG") || name.as_ref() == "LOG_SENSITIVE_BODIES" {
            return Err(TargetRefusal::AmbientOverride {
                name: name.into_owned(),
            });
        }
    }

    Ok(())
}

/// Parse and strictly validate a local-only loopback Redis URL.
pub(crate) fn parse_local_redis_url(raw: &str) -> Result<ValidatedRedisTarget, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidRedisUrl { reason };

    validate_raw_url_bytes(raw).map_err(err)?;

    let url = Url::parse(raw).map_err(|_| err("is not a valid URL"))?;
    let tls = match url.scheme() {
        "redis" => false,
        "rediss" => true,
        _ => return Err(err("must use the redis:// or rediss:// scheme")),
    };

    if url.cannot_be_a_base() {
        return Err(err("must include a loopback authority"));
    }

    if url.query().is_some() {
        return Err(err("must not include query parameters"));
    }

    if url.fragment().is_some() {
        return Err(err("must not include a URL fragment"));
    }

    let host = validate_loopback_host(url.host()).map_err(err)?;
    let port = url.port().unwrap_or(DEFAULT_REDIS_PORT);
    if port == 0 {
        return Err(err("must use a non-zero TCP port"));
    }

    let db = parse_redis_db(url.path()).map_err(err)?;
    let username = decode_optional_credential(url.username(), false).map_err(err)?;
    let password = match url.password() {
        Some(raw_password) => decode_optional_credential(raw_password, true).map_err(err)?,
        None => None,
    };

    Ok(ValidatedRedisTarget {
        host,
        port,
        tls,
        db,
        username,
        password,
    })
}

/// Parse and strictly validate a local-only loopback PostgreSQL URL.
pub(crate) fn parse_local_postgres_url(
    raw: &str,
) -> Result<ValidatedPostgresTarget, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidPostgresUrl { reason };

    validate_raw_url_bytes(raw).map_err(err)?;

    let url = Url::parse(raw).map_err(|_| err("is not a valid URL"))?;
    if !matches!(url.scheme(), "postgres" | "postgresql") {
        return Err(err("must use the postgres:// or postgresql:// scheme"));
    }

    if url.cannot_be_a_base() {
        return Err(err("must include a loopback authority"));
    }

    if url.fragment().is_some() {
        return Err(err("must not include a URL fragment"));
    }

    let host = validate_loopback_host(url.host()).map_err(err)?;
    let port = url.port().unwrap_or(DEFAULT_POSTGRES_PORT);
    if port == 0 {
        return Err(err("must use a non-zero TCP port"));
    }

    let database = parse_postgres_database(url.path()).map_err(err)?;
    let ssl_mode = parse_postgres_query(&url).map_err(err)?;
    let username = decode_optional_credential(url.username(), false).map_err(err)?;
    let password = match url.password() {
        Some(raw_password) => decode_optional_credential(raw_password, true).map_err(err)?,
        None => None,
    };

    Ok(ValidatedPostgresTarget {
        host,
        port,
        database,
        username,
        password,
        ssl_mode,
    })
}

/// Stream trimmed non-empty lines from `reader` into `sink` in order.
pub(crate) async fn stream_lines<R, S>(
    mut reader: R,
    sink: &S,
    stream_id: &StreamId,
    cleanup: bool,
) -> Result<StreamSummary, Report>
where
    R: BufRead,
    S: StreamSink,
{
    if cleanup {
        sink.cleanup(stream_id).await?;
    }

    let mut appended_lines = 0usize;
    let mut skipped_empty_lines = 0usize;
    let mut line = String::new();

    loop {
        line.clear();
        let bytes_read = reader
            .read_line(&mut line)
            .map_err(|err| report!("failed to read from stdin: {err}"))?;
        if bytes_read == 0 {
            break;
        }

        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            skipped_empty_lines += 1;
            continue;
        }

        sink.append(stream_id, serde_json::Value::String(trimmed.to_owned()))
            .await?;
        appended_lines += 1;
    }

    Ok(StreamSummary {
        stream: stream_id.to_string(),
        entity_type: stream_id.entity_type,
        entity_id: stream_id.entity_id.clone(),
        stream_id: stream_id.stream_id.clone(),
        cleaned_up: cleanup,
        appended_lines,
        skipped_empty_lines,
    })
}

fn validate_raw_url_bytes(raw: &str) -> Result<(), &'static str> {
    if raw.is_empty() {
        return Err("must not be empty");
    }

    if raw.trim() != raw {
        return Err("must not have leading or trailing whitespace");
    }

    if raw.bytes().any(|byte| byte == 0 || byte.is_ascii_control()) {
        return Err("must not contain NUL or control characters");
    }

    Ok(())
}

/// Validate a URL host as strictly loopback.
///
/// WHATWG URL parsing classifies `postgres://`, `postgresql://`, `redis://`, and `rediss://`
/// as non-special schemes, so numeric IPv4 literals arrive as `Host::Domain` rather than
/// `Host::Ipv4`. Reject percent-encoding, multi-host lists, non-canonical IPv4 forms, and any
/// non-loopback address.
fn validate_loopback_host(host: Option<Host<&str>>) -> Result<String, &'static str> {
    let Some(host) = host else {
        return Err("must specify a loopback host");
    };

    match host {
        Host::Ipv4(ip) if ip.is_loopback() => Ok(ip.to_string()),
        Host::Ipv6(ip) if ip.is_loopback() => Ok(ip.to_string()),
        Host::Domain(domain) => {
            if domain.is_empty()
                || domain.contains('%')
                || domain.contains(',')
                || domain.starts_with('/')
            {
                return Err("must target a single loopback host");
            }

            if domain.eq_ignore_ascii_case("localhost") {
                return Ok("localhost".to_owned());
            }

            if let Ok(ip) = domain.parse::<Ipv4Addr>()
                && ip.is_loopback()
            {
                return Ok(ip.to_string());
            }

            Err("must target a loopback host (localhost, 127.0.0.0/8, or [::1])")
        }
        Host::Ipv4(_) | Host::Ipv6(_) => {
            Err("must target a loopback host (localhost, 127.0.0.0/8, or [::1])")
        }
    }
}

fn parse_redis_db(path: &str) -> Result<i64, &'static str> {
    if path.is_empty() || path == "/" {
        return Ok(0);
    }

    let Some(raw_db) = path.strip_prefix('/') else {
        return Err("has an invalid database path");
    };

    if raw_db.is_empty() || !raw_db.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("database path must be a non-negative integer");
    }

    raw_db
        .parse::<i64>()
        .map_err(|_| "database index is out of range")
}

fn parse_postgres_database(path: &str) -> Result<String, &'static str> {
    let Some(raw_db) = path.strip_prefix('/') else {
        return Err("must specify a database name");
    };

    if raw_db.is_empty() || raw_db.contains('/') {
        return Err("must specify a single database name");
    }

    let decoded =
        urlencoding::decode(raw_db).map_err(|_| "has an invalid database name encoding")?;
    if decoded.is_empty()
        || decoded
            .bytes()
            .any(|byte| byte == 0 || byte.is_ascii_control())
    {
        return Err("has an invalid database name");
    }

    Ok(decoded.into_owned())
}

fn parse_postgres_query(url: &Url) -> Result<Option<LocalSslMode>, &'static str> {
    let Some(raw_query) = url.query() else {
        return Ok(None);
    };

    if raw_query.is_empty() {
        return Err("contains an empty query string");
    }

    let mut ssl_mode = None;
    for (key, value) in url.query_pairs() {
        if key != "sslmode" {
            return Err("contains unsupported query parameters");
        }

        if ssl_mode.is_some() {
            return Err("contains duplicate sslmode parameters");
        }

        let parsed = match value.as_ref() {
            "disable" => LocalSslMode::Disable,
            "allow" => LocalSslMode::Allow,
            "prefer" => LocalSslMode::Prefer,
            "require" => LocalSslMode::Require,
            _ => return Err("uses an unsupported sslmode value"),
        };
        ssl_mode = Some(parsed);
    }

    Ok(ssl_mode)
}

fn decode_optional_credential(
    raw: &str,
    allow_empty: bool,
) -> Result<Option<String>, &'static str> {
    if raw.is_empty() {
        return if allow_empty {
            Ok(Some(String::new()))
        } else {
            Ok(None)
        };
    }

    let decoded = urlencoding::decode(raw).map_err(|_| "has invalid credential encoding")?;
    if decoded
        .bytes()
        .any(|byte| byte == 0 || byte.is_ascii_control())
    {
        return Err("must not contain NUL or control characters in credentials");
    }

    Ok(Some(decoded.into_owned()))
}
