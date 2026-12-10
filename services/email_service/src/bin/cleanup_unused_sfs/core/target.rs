use std::ffi::OsString;
use std::fmt;
use std::net::Ipv4Addr;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use macro_env::Environment;
use service_urls::StaticFileServiceUrl;
use thiserror::Error;
use url::{Host, Origin, Url};

const DEFAULT_POSTGRES_PORT: u16 = 5432;
pub(crate) const DEFAULT_UUIDS_FILE: &str = "unused_sfs_uuids.txt";
pub(crate) const DEFAULT_BATCH_SIZE: usize = 50;
pub(crate) const MAX_BATCH_SIZE: usize = 100;
pub(crate) const DEFAULT_CONCURRENCY: usize = 5;

const DEFAULT_BATCH_SIZE_NONZERO: NonZeroUsize = match NonZeroUsize::new(DEFAULT_BATCH_SIZE) {
    Some(value) => value,
    None => NonZeroUsize::MIN,
};

const DEFAULT_CONCURRENCY_NONZERO: NonZeroUsize = match NonZeroUsize::new(DEFAULT_CONCURRENCY) {
    Some(value) => value,
    None => NonZeroUsize::MIN,
};

/// Bounded bulk-delete batch size (`1..=100`, matching SFS bulk-delete API limits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BatchSize(NonZeroUsize);

impl BatchSize {
    pub(crate) const DEFAULT: Self = Self(DEFAULT_BATCH_SIZE_NONZERO);

    pub(crate) fn try_new(value: usize) -> Result<Self, BatchSizeError> {
        let non_zero = NonZeroUsize::new(value).ok_or(BatchSizeError::OutOfRange)?;
        if non_zero.get() > MAX_BATCH_SIZE {
            return Err(BatchSizeError::OutOfRange);
        }
        Ok(Self(non_zero))
    }

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }
}

impl FromStr for BatchSize {
    type Err = BatchSizeError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let trimmed = raw.trim();
        let parsed = trimmed
            .parse::<usize>()
            .map_err(|_| BatchSizeError::InvalidInteger)?;
        Self::try_new(parsed)
    }
}

impl fmt::Display for BatchSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Validation error for `--batch-size` and `BULK_BATCH_SIZE`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum BatchSizeError {
    #[error("batch size must be a positive integer between 1 and {MAX_BATCH_SIZE}")]
    InvalidInteger,
    #[error("batch size must be between 1 and {MAX_BATCH_SIZE}")]
    OutOfRange,
}

/// Supported PostgreSQL `sslmode` values validated at startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SslMode {
    Disable,
    Allow,
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

/// Validated PostgreSQL connection parameters with credential-redacted `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ValidatedPostgresTarget {
    host: String,
    port: u16,
    database: String,
    username: Option<String>,
    password: Option<String>,
    ssl_mode: SslMode,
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

    pub(crate) fn ssl_mode(&self) -> SslMode {
        self.ssl_mode
    }

    /// Credential-free `host:port/database` summary safe for prompts, reports, and logs.
    pub(crate) fn sanitized_display(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}/{}", self.host, self.port, self.database)
        } else {
            format!("{}:{}/{}", self.host, self.port, self.database)
        }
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

/// Validated Static File Service base URL bound to the selected environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValidatedSfsUrl {
    url: String,
    origin: Origin,
}

impl ValidatedSfsUrl {
    pub(crate) fn as_str(&self) -> &str {
        &self.url
    }

    pub(crate) fn origin(&self) -> &Origin {
        &self.origin
    }
}

/// Validated destination URL prefix bound to `ValidatedSfsUrl` and ending with `/file/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValidatedDestinationUrlPrefix {
    prefix: String,
}

impl ValidatedDestinationUrlPrefix {
    pub(crate) fn as_str(&self) -> &str {
        &self.prefix
    }
}

/// Validated internal auth key for SFS with redacted `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ValidatedInternalAuthKey(String);

impl ValidatedInternalAuthKey {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ValidatedInternalAuthKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ValidatedInternalAuthKey([REDACTED])")
    }
}

/// Fail-closed refusal reasons that exit with status `3` before connecting or deleting.
///
/// Messages must never echo raw URLs, credentials, auth keys, or ambient env values.
#[derive(Debug, Error)]
pub(crate) enum TargetRefusal {
    #[error("--execute requires an interactive terminal for confirmation, or pass --yes")]
    NonTtyExecuteRequiresYes,
    #[error("confirmation was not received; no files or mappings were deleted")]
    ConfirmationDeclined,
    #[error("unset {name:?} before running cleanup_unused_sfs")]
    AmbientOverride { name: String },
    #[error("ENVIRONMENT={ambient} disagrees with --env {selected}")]
    EnvironmentDisagrees {
        selected: Environment,
        ambient: Environment,
    },
    #[error("ENVIRONMENT is not a valid environment for --env {selected}")]
    InvalidAmbientEnvironment { selected: Environment },
    #[error("environment variable {name:?} is not valid UTF-8")]
    NonUtf8EnvVar { name: &'static str },
    #[error("PostgreSQL URL {reason}")]
    InvalidPostgresUrl { reason: &'static str },
    #[error("SFS URL {reason}")]
    InvalidSfsUrl { reason: &'static str },
    #[error("destination URL prefix {reason}")]
    InvalidDestinationUrlPrefix { reason: &'static str },
    #[error("INTERNAL_AUTH_KEY {reason}")]
    InvalidInternalAuthKey { reason: &'static str },
}

/// Configuration errors that fail operationally with status `1` before connecting.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ConfigError {
    #[error("DATABASE_URL is not set")]
    MissingDatabaseUrl,
    #[error("INTERNAL_AUTH_KEY is not set")]
    MissingInternalAuthKey,
    #[error("UUIDs file path {reason}")]
    InvalidUuidsFile { reason: &'static str },
    #[error("BULK_BATCH_SIZE {0}")]
    InvalidBatchSize(#[source] BatchSizeError),
    #[error("BULK_CONCURRENCY must be a positive integer")]
    InvalidConcurrency,
}

/// Exhaustive equality check for `macro_env::Environment`.
pub(crate) fn same_environment(left: Environment, right: Environment) -> bool {
    matches!(
        (left, right),
        (Environment::Local, Environment::Local)
            | (Environment::Develop, Environment::Develop)
            | (Environment::Production, Environment::Production)
    )
}

/// Refuse ambient `ENVIRONMENT` when it is set and disagrees with `--env`.
pub(crate) fn validate_ambient_environment(
    selected: Environment,
    ambient: Option<&str>,
) -> Result<(), TargetRefusal> {
    let Some(raw) = ambient else {
        return Ok(());
    };

    let parsed = Environment::from_str(raw)
        .map_err(|_| TargetRefusal::InvalidAmbientEnvironment { selected })?;

    if !same_environment(selected, parsed) {
        return Err(TargetRefusal::EnvironmentDisagrees {
            selected,
            ambient: parsed,
        });
    }

    Ok(())
}

/// Refuse ambient `PG*` variables and `LOG_SENSITIVE_BODIES`.
pub(crate) fn validate_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
) -> Result<(), TargetRefusal> {
    for key in keys {
        let name = key.to_string_lossy();
        let is_pg = name.starts_with("PG");
        let is_sensitive_logging = name.as_ref() == "LOG_SENSITIVE_BODIES";

        if is_pg || is_sensitive_logging {
            return Err(TargetRefusal::AmbientOverride {
                name: name.into_owned(),
            });
        }
    }

    Ok(())
}

/// Validate a UUIDs file path (non-empty, non-whitespace, no NUL or control bytes).
pub(crate) fn validate_uuids_file_path(raw: &str) -> Result<PathBuf, &'static str> {
    if raw.trim().is_empty() {
        return Err("must not be empty");
    }

    if raw.bytes().any(|byte| byte == 0 || byte.is_ascii_control()) {
        return Err("must not contain NUL or control characters");
    }

    Ok(PathBuf::from(raw))
}

/// Resolve the UUIDs file path from CLI flag, `UNUSED_UUIDS_FILE`, or default.
pub(crate) fn resolve_uuids_file(
    cli_path: Option<&Path>,
    env_path: Option<&str>,
) -> Result<PathBuf, ConfigError> {
    if let Some(path) = cli_path {
        let raw = path.to_str().ok_or(ConfigError::InvalidUuidsFile {
            reason: "must be valid UTF-8",
        })?;
        return validate_uuids_file_path(raw)
            .map_err(|reason| ConfigError::InvalidUuidsFile { reason });
    }

    match env_path {
        Some(raw) => {
            validate_uuids_file_path(raw).map_err(|reason| ConfigError::InvalidUuidsFile { reason })
        }
        None => Ok(PathBuf::from(DEFAULT_UUIDS_FILE)),
    }
}

/// Resolve bulk batch size from CLI flag, `BULK_BATCH_SIZE`, or default (`50`).
pub(crate) fn resolve_batch_size(
    cli_batch_size: Option<BatchSize>,
    env_batch_size: Option<&str>,
) -> Result<BatchSize, ConfigError> {
    if let Some(batch_size) = cli_batch_size {
        return Ok(batch_size);
    }

    match env_batch_size {
        Some(raw) => raw
            .parse::<BatchSize>()
            .map_err(ConfigError::InvalidBatchSize),
        None => Ok(BatchSize::DEFAULT),
    }
}

/// Resolve bulk concurrency from CLI flag, `BULK_CONCURRENCY`, or default (`5`).
pub(crate) fn resolve_concurrency(
    cli_concurrency: Option<NonZeroUsize>,
    env_concurrency: Option<&str>,
) -> Result<NonZeroUsize, ConfigError> {
    if let Some(concurrency) = cli_concurrency {
        return Ok(concurrency);
    }

    match env_concurrency {
        Some(raw) => raw
            .trim()
            .parse::<NonZeroUsize>()
            .map_err(|_| ConfigError::InvalidConcurrency),
        None => Ok(DEFAULT_CONCURRENCY_NONZERO),
    }
}

/// Validate `INTERNAL_AUTH_KEY` without ever echoing its value.
pub(crate) fn validate_internal_auth_key(
    raw: &str,
) -> Result<ValidatedInternalAuthKey, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidInternalAuthKey { reason };

    if raw.is_empty() {
        return Err(err("must not be empty"));
    }

    if raw.trim() != raw {
        return Err(err("must not have leading or trailing whitespace"));
    }

    if raw
        .bytes()
        .any(|byte| byte == 0 || byte.is_ascii_control() || !(0x20..=0x7E).contains(&byte))
    {
        return Err(err("must be a valid ASCII HTTP header value"));
    }

    Ok(ValidatedInternalAuthKey(raw.to_owned()))
}

/// Parse and strictly validate `DATABASE_URL` for the selected environment.
pub(crate) fn parse_postgres_url(
    environment: Environment,
    raw: &str,
) -> Result<ValidatedPostgresTarget, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidPostgresUrl { reason };

    validate_raw_url_bytes(raw).map_err(err)?;

    let url = Url::parse(raw).map_err(|_| err("is not a valid URL"))?;
    if !matches!(url.scheme(), "postgres" | "postgresql") {
        return Err(err("must use the postgres:// or postgresql:// scheme"));
    }

    if url.cannot_be_a_base() {
        return Err(err("must include a host authority"));
    }

    if url.fragment().is_some() {
        return Err(err("must not include a URL fragment"));
    }

    let host = match environment {
        Environment::Local => validate_loopback_host(url.host()).map_err(err)?,
        Environment::Develop | Environment::Production => {
            validate_remote_postgres_host(environment, url.host()).map_err(err)?
        }
    };

    let port = url.port().unwrap_or(DEFAULT_POSTGRES_PORT);
    if port == 0 {
        return Err(err("must use a non-zero TCP port"));
    }

    let database = parse_postgres_database(url.path()).map_err(err)?;
    let ssl_mode = parse_postgres_query(environment, &url).map_err(err)?;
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

/// Resolve and validate the Static File Service URL strictly for the selected environment.
///
/// Any ambient `OVERRIDE_STATIC_FILE_SERVICE_URL` is always validated against `--env` so
/// cross-environment overrides fail closed with exit code `3`.
pub(crate) fn resolve_sfs_url(
    environment: Environment,
    cli_sfs_url: Option<&str>,
    env_sfs_url: Option<&str>,
    env_override_sfs_url: Option<&str>,
) -> Result<ValidatedSfsUrl, TargetRefusal> {
    let validated_override = match env_override_sfs_url {
        Some(raw) => Some(validate_sfs_url(environment, raw)?),
        None => None,
    };

    if let Some(raw) = cli_sfs_url {
        return validate_sfs_url(environment, raw);
    }

    match (env_sfs_url, validated_override) {
        (Some(raw_sfs), Some(override_url)) => {
            let validated_sfs = validate_sfs_url(environment, raw_sfs)?;
            if validated_sfs.as_str() != override_url.as_str() {
                return Err(TargetRefusal::InvalidSfsUrl {
                    reason: "SFS_URL and OVERRIDE_STATIC_FILE_SERVICE_URL conflict",
                });
            }
            Ok(validated_sfs)
        }
        (Some(raw_sfs), None) => validate_sfs_url(environment, raw_sfs),
        (None, Some(override_url)) => Ok(override_url),
        (None, None) => {
            let default = StaticFileServiceUrl::default_for_environment(environment);
            validate_sfs_url(environment, default.as_str())
        }
    }
}

/// Validate a Static File Service base URL against the selected environment.
pub(crate) fn validate_sfs_url(
    environment: Environment,
    raw: &str,
) -> Result<ValidatedSfsUrl, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidSfsUrl { reason };

    let url = parse_and_validate_http_service_url(environment, raw).map_err(err)?;
    let normalized = url.as_str().trim_end_matches('/').to_owned();
    let origin = url.origin();

    Ok(ValidatedSfsUrl {
        url: normalized,
        origin,
    })
}

/// Resolve and validate `DESTINATION_URL_PREFIX` against `--env` and the resolved `SFS_URL`.
pub(crate) fn resolve_destination_url_prefix(
    environment: Environment,
    sfs_url: &ValidatedSfsUrl,
    cli_prefix: Option<&str>,
    env_prefix: Option<&str>,
) -> Result<ValidatedDestinationUrlPrefix, TargetRefusal> {
    match cli_prefix.or(env_prefix) {
        Some(raw) => validate_destination_url_prefix(environment, sfs_url, raw),
        None => {
            let default_prefix = format!("{}/file/", sfs_url.as_str());
            validate_destination_url_prefix(environment, sfs_url, &default_prefix)
        }
    }
}

/// Validate a destination URL prefix against `--env` and `sfs_url`.
pub(crate) fn validate_destination_url_prefix(
    environment: Environment,
    sfs_url: &ValidatedSfsUrl,
    raw: &str,
) -> Result<ValidatedDestinationUrlPrefix, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidDestinationUrlPrefix { reason };

    let url = parse_and_validate_http_service_url(environment, raw).map_err(err)?;

    if &url.origin() != sfs_url.origin() {
        return Err(err("origin must match the resolved SFS URL"));
    }

    if !url.path().ends_with("/file/") {
        return Err(err("path must end with /file/"));
    }

    Ok(ValidatedDestinationUrlPrefix {
        prefix: url.as_str().to_owned(),
    })
}

fn parse_and_validate_http_service_url(
    environment: Environment,
    raw: &str,
) -> Result<Url, &'static str> {
    validate_raw_url_bytes(raw)?;

    if raw.contains('\\') || raw.contains("..") {
        return Err("must not contain backslashes or parent-directory segments");
    }

    let url = Url::parse(raw).map_err(|_| "is not a valid URL")?;
    if url.cannot_be_a_base()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("has unsupported URL fields");
    }

    if url.port() == Some(0) {
        return Err("must use a non-zero TCP port");
    }

    match environment {
        Environment::Local => {
            if !matches!(url.scheme(), "http" | "https") {
                return Err("must use http:// or https:// for --env local");
            }
            validate_loopback_host(url.host())?;
        }
        Environment::Develop | Environment::Production => {
            if url.scheme() != "https" {
                return Err("must use https:// for remote environments");
            }
            if matches!(url.host(), Some(Host::Ipv4(ip)) if raw_host_differs_from_canonical_ipv4(raw, ip))
            {
                return Err("must not use shorthand or non-canonical IPv4 addresses");
            }
            validate_remote_sfs_host(environment, url.host())?;
        }
    }

    Ok(url)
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
/// WHATWG URL parsing classifies `postgres://` and `postgresql://` as non-special schemes,
/// so numeric IPv4 literals arrive as `Host::Domain` rather than `Host::Ipv4`.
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

/// Validate a remote host, refusing loopback, unspecified, `*.localhost`,
/// IPv4-mapped/compatible local IPv6, and shorthand/non-canonical IPv4 forms.
fn validate_non_loopback_host(host: Option<Host<&str>>) -> Result<String, &'static str> {
    let Some(host) = host else {
        return Err("must specify a remote host");
    };

    match host {
        Host::Ipv4(ip) => {
            if ip.is_loopback() || ip.is_unspecified() {
                return Err("must not target loopback or unspecified addresses");
            }
            Ok(ip.to_string())
        }
        Host::Ipv6(ip) => {
            let mapped_local = ip
                .to_ipv4_mapped()
                .is_some_and(|v4| v4.is_loopback() || v4.is_unspecified());
            let segments = ip.segments();
            let compat_local = segments[..6] == [0, 0, 0, 0, 0, 0] && {
                let v4 = Ipv4Addr::from(((u32::from(segments[6])) << 16) | u32::from(segments[7]));
                v4.is_loopback() || v4.is_unspecified()
            };
            if ip.is_loopback() || ip.is_unspecified() || mapped_local || compat_local {
                return Err("must not target loopback or unspecified addresses");
            }
            Ok(ip.to_string())
        }
        Host::Domain(domain) => {
            if domain.is_empty()
                || domain.contains('%')
                || domain.contains(',')
                || domain.starts_with('/')
            {
                return Err("must target a single remote host");
            }

            let normalized = domain.trim_end_matches('.');
            if normalized.is_empty() || is_local_domain(normalized) {
                return Err("must not target a local or loopback host");
            }

            // Catch canonical and shorthand/octal/hex IPv4 literals that WHATWG leaves
            // as `Host::Domain` on non-special schemes like `postgres://`.
            if let Some(ipv4_check) = inspect_numeric_host(normalized) {
                match ipv4_check {
                    NumericHost::Canonical(ip) => {
                        if ip.is_loopback() || ip.is_unspecified() {
                            return Err("must not target loopback or unspecified addresses");
                        }
                        return Ok(ip.to_string());
                    }
                    NumericHost::ShorthandOrNonCanonical => {
                        return Err("must not use shorthand or non-canonical IPv4 addresses");
                    }
                }
            }

            Ok(domain.to_owned())
        }
    }
}

fn raw_host_differs_from_canonical_ipv4(raw: &str, ip: Ipv4Addr) -> bool {
    let Some((_, after_scheme)) = raw.split_once("://") else {
        return false;
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let raw_host = host_port.split(':').next().unwrap_or(host_port);
    raw_host != ip.to_string()
}

fn is_local_domain(normalized: &str) -> bool {
    let lower = normalized.to_ascii_lowercase();
    lower == "localhost"
        || lower == "localhost.localdomain"
        || lower == "localstack"
        || lower.ends_with(".localhost")
        || lower.ends_with(".localhost.localdomain")
}

enum NumericHost {
    Canonical(Ipv4Addr),
    ShorthandOrNonCanonical,
}

/// Detect canonical dotted-quad IPv4 vs shorthand/hex/octal/integer IPv4 forms
/// (such as `127.1`, `2130706433`, `0x7f000001`, `0177.0.0.1`, or `0`).
fn inspect_numeric_host(normalized: &str) -> Option<NumericHost> {
    if let Ok(ip) = normalized.parse::<Ipv4Addr>() {
        if normalized == ip.to_string() {
            return Some(NumericHost::Canonical(ip));
        }
        return Some(NumericHost::ShorthandOrNonCanonical);
    }

    let parts: Vec<&str> = normalized.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }

    let last = *parts.last()?;
    if parse_ipv4_part(last).is_some()
        || last.bytes().all(|byte| byte.is_ascii_digit()) && !last.is_empty()
    {
        return Some(NumericHost::ShorthandOrNonCanonical);
    }

    None
}

fn parse_ipv4_part(part: &str) -> Option<u64> {
    if part.is_empty() {
        return None;
    }

    if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
        if hex.is_empty() {
            return None;
        }
        return u64::from_str_radix(hex, 16).ok();
    }

    if part.len() > 1 && part.starts_with('0') {
        return u64::from_str_radix(&part[1..], 8).ok();
    }

    part.parse::<u64>().ok()
}

fn has_env_token(label: &str, token: &str) -> bool {
    label
        .split(['-', '_'])
        .any(|segment| segment.eq_ignore_ascii_case(token))
}

fn host_has_env_token(host: &str, token: &str) -> bool {
    host.trim_end_matches('.')
        .split('.')
        .any(|label| has_env_token(label, token))
}

fn default_sfs_host(url_str: &str) -> Option<&str> {
    url_str
        .strip_prefix("https://")
        .or_else(|| url_str.strip_prefix("http://"))
        .map(|rest| rest.split(['/', ':']).next().unwrap_or_default())
}

fn validate_remote_postgres_host(
    environment: Environment,
    host: Option<Host<&str>>,
) -> Result<String, &'static str> {
    let resolved = validate_non_loopback_host(host)?;

    match environment {
        Environment::Develop => {
            if host_has_env_token(&resolved, "prod")
                || host_has_env_token(&resolved, "prd")
                || host_has_env_token(&resolved, "local")
            {
                return Err(
                    "host appears to target another environment while --env dev was selected",
                );
            }
        }
        Environment::Production => {
            if host_has_env_token(&resolved, "dev") || host_has_env_token(&resolved, "local") {
                return Err(
                    "host appears to target another environment while --env prod was selected",
                );
            }
        }
        Environment::Local => {}
    }

    Ok(resolved)
}

fn validate_remote_sfs_host(
    environment: Environment,
    host: Option<Host<&str>>,
) -> Result<String, &'static str> {
    let resolved = validate_non_loopback_host(host)?;
    let normalized = resolved.trim_end_matches('.');

    match environment {
        Environment::Develop => {
            let is_prod_default = default_sfs_host(StaticFileServiceUrl::PROD)
                .is_some_and(|prod_host| normalized.eq_ignore_ascii_case(prod_host));
            if is_prod_default
                || host_has_env_token(normalized, "prod")
                || host_has_env_token(normalized, "prd")
                || host_has_env_token(normalized, "local")
            {
                return Err(
                    "host appears to target another environment while --env dev was selected",
                );
            }
        }
        Environment::Production => {
            let is_dev_default = default_sfs_host(StaticFileServiceUrl::DEV)
                .is_some_and(|dev_host| normalized.eq_ignore_ascii_case(dev_host));
            if is_dev_default
                || host_has_env_token(normalized, "dev")
                || host_has_env_token(normalized, "local")
            {
                return Err(
                    "host appears to target another environment while --env prod was selected",
                );
            }
        }
        Environment::Local => {}
    }

    Ok(resolved)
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

fn parse_postgres_query(environment: Environment, url: &Url) -> Result<SslMode, &'static str> {
    let default_ssl = match environment {
        Environment::Local => SslMode::Prefer,
        Environment::Develop | Environment::Production => SslMode::Require,
    };

    let Some(raw_query) = url.query() else {
        return Ok(default_ssl);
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
            "disable" => SslMode::Disable,
            "allow" => SslMode::Allow,
            "prefer" => SslMode::Prefer,
            "require" => SslMode::Require,
            "verify-ca" => SslMode::VerifyCa,
            "verify-full" => SslMode::VerifyFull,
            _ => return Err("uses an unsupported sslmode value"),
        };

        if matches!(environment, Environment::Develop | Environment::Production)
            && matches!(parsed, SslMode::Disable | SslMode::Allow | SslMode::Prefer)
        {
            return Err(
                "requires sslmode=require, verify-ca, or verify-full for remote environments",
            );
        }

        ssl_mode = Some(parsed);
    }

    Ok(ssl_mode.unwrap_or(default_ssl))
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
