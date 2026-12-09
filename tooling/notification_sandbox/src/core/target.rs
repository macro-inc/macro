//! Local-only target validation, SNS endpoint ARN parsing, and secret wrappers.

use std::{ffi::OsString, fmt, net::Ipv4Addr, str::FromStr, sync::Arc};

use macro_user_id::user_id::MacroUserIdStr;
use thiserror::Error;
use url::{Host, Url};

pub(crate) const DEFAULT_DATABASE_URL: &str = "postgres://user:password@localhost:5432/macrodb";
pub(crate) const DEFAULT_REDIS_URI: &str = "redis://localhost:6379";
pub(crate) const DEFAULT_URL_SIGNING_HMAC: &str = "sandbox-default-hmac-secret";

const DEFAULT_POSTGRES_PORT: u16 = 5432;
const DEFAULT_REDIS_PORT: u16 = 6379;

const TRACKED_ENV_VARS: [&str; 3] = ["DATABASE_URL", "REDIS_URI", "URL_SIGNING_HMAC"];

/// Supported `sslmode` values for local loopback PostgreSQL connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalSslMode {
    Disable,
    Allow,
    Prefer,
    Require,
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

/// Validated AWS SNS platform endpoint ARN (`arn:aws:sns:<region>:<account>:endpoint/...`).
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct SnsEndpointArn(String);

impl SnsEndpointArn {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn parse(raw: &str) -> Result<Self, TargetRefusal> {
        let err = |reason: &'static str| TargetRefusal::InvalidSnsEndpointArn { reason };

        if raw.is_empty() {
            return Err(err("must not be empty"));
        }

        if raw.chars().any(char::is_whitespace)
            || raw.bytes().any(|byte| byte == 0 || byte.is_ascii_control())
        {
            return Err(err("must not contain whitespace or control characters"));
        }

        let Some(rest) = raw.strip_prefix("arn:aws:sns:") else {
            return Err(err("must start with arn:aws:sns:"));
        };

        let mut parts = rest.splitn(3, ':');
        let (Some(region), Some(account), Some(resource)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(err(
                "must have the form arn:aws:sns:<region>:<account>:endpoint/<platform>/<app>/<id>",
            ));
        };

        if region.is_empty()
            || !region
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(err("must include a valid AWS region"));
        }

        if account.is_empty() || !account.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(err("must include a numeric AWS account ID"));
        }

        let Some(endpoint_path) = resource.strip_prefix("endpoint/") else {
            return Err(err("must target an SNS endpoint/ resource"));
        };

        let segments: Vec<&str> = endpoint_path.split('/').collect();
        if segments.len() < 2 || segments.iter().any(|segment| segment.is_empty()) {
            return Err(err(
                "must include a non-empty endpoint/<platform>/... resource path",
            ));
        }

        Ok(Self(raw.to_owned()))
    }
}

impl FromStr for SnsEndpointArn {
    type Err = TargetRefusal;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl fmt::Display for SnsEndpointArn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for SnsEndpointArn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SnsEndpointArn").field(&self.0).finish()
    }
}

/// Validated email address normalized via `MacroUserIdStr::try_from_email`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ValidatedEmail(String);

impl ValidatedEmail {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn parse(raw: &str) -> Result<Self, &'static str> {
        if raw.is_empty()
            || raw.trim() != raw
            || raw.bytes().any(|byte| byte == 0 || byte.is_ascii_control())
        {
            return Err("email must be non-empty without control characters or whitespace");
        }

        let user_id = MacroUserIdStr::try_from_email(raw)
            .map_err(|_| "expected a valid email address (for example user@example.com)")?;
        Ok(Self(user_id.email_str().to_owned()))
    }
}

impl FromStr for ValidatedEmail {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl fmt::Display for ValidatedEmail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for ValidatedEmail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ValidatedEmail").field(&self.0).finish()
    }
}

/// Redacted wrapper for the URL signing HMAC secret read once at startup.
#[derive(Clone)]
pub(crate) struct SigningSecret(Arc<str>);

impl SigningSecret {
    pub(crate) fn from_optional_env(value: Option<&str>) -> Self {
        match value {
            Some(secret) if !secret.is_empty() => Self(Arc::from(secret)),
            _ => Self(Arc::from(DEFAULT_URL_SIGNING_HMAC)),
        }
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

impl fmt::Debug for SigningSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SigningSecret([REDACTED])")
    }
}

/// Policy and target safety refusals that abort before connecting or publishing.
///
/// Messages must never echo raw URLs, credentials, or environment variable values.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum TargetRefusal {
    #[error("unset {name:?} before running notification_sandbox")]
    AmbientOverride { name: String },
    #[error("environment variable {name:?} is not valid UTF-8")]
    NonUtf8EnvVar { name: &'static str },
    #[error("PostgreSQL URL {reason}")]
    InvalidPostgresUrl { reason: &'static str },
    #[error("Redis URL {reason}")]
    InvalidRedisUrl { reason: &'static str },
    #[error("SNS endpoint ARN {reason}")]
    InvalidSnsEndpointArn { reason: &'static str },
    #[error("--endpoint-arn can only be used with --sns-mode real")]
    EndpointArnWithMockSns,
    #[error("real AWS SNS publishing was not confirmed; pass --yes or confirm interactively")]
    RealSnsNotConfirmed,
}

/// Refuse ambient `PG*`, `LOG_SENSITIVE_BODIES`, and non-UTF-8 tracked env vars.
pub(crate) fn validate_process_overrides(
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<(), TargetRefusal> {
    for (key, value) in env {
        let name = key.to_string_lossy();
        if name.starts_with("PG") || name.as_ref() == "LOG_SENSITIVE_BODIES" {
            return Err(TargetRefusal::AmbientOverride {
                name: name.into_owned(),
            });
        }

        if let Some(&tracked) = TRACKED_ENV_VARS
            .iter()
            .find(|&&tracked| tracked == name.as_ref())
            && value.to_str().is_none()
        {
            return Err(TargetRefusal::NonUtf8EnvVar { name: tracked });
        }
    }

    Ok(())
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
