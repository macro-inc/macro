use std::ffi::OsString;
use std::fmt;
use std::net::Ipv4Addr;
use std::num::NonZeroUsize;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use macro_env::Environment;
use thiserror::Error;
use url::{Host, Url};

const DEFAULT_POSTGRES_PORT: u16 = 5432;
pub(crate) const DEFAULT_USED_UUIDS_FILE: &str = "used_sfs_uuids.txt";
pub(crate) const DEFAULT_ALL_MAPPINGS_FILE: &str = "all_sfs_mappings.txt";
pub(crate) const DEFAULT_UNUSED_UUIDS_FILE: &str = "unused_sfs_uuids.txt";
pub(crate) const DEFAULT_EXTRACTION_CONCURRENCY: usize = 100;
pub(crate) const MAX_EXTRACTION_CONCURRENCY: usize = 1_000;

const DEFAULT_EXTRACTION_CONCURRENCY_NONZERO: NonZeroUsize =
    match NonZeroUsize::new(DEFAULT_EXTRACTION_CONCURRENCY) {
        Some(value) => value,
        None => NonZeroUsize::MIN,
    };

/// Bounded UUID extraction concurrency (`1..=1000`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExtractionConcurrency(NonZeroUsize);

impl ExtractionConcurrency {
    pub(crate) const DEFAULT: Self = Self(DEFAULT_EXTRACTION_CONCURRENCY_NONZERO);

    pub(crate) fn try_new(value: usize) -> Result<Self, ExtractionConcurrencyError> {
        let non_zero = NonZeroUsize::new(value).ok_or(ExtractionConcurrencyError::OutOfRange)?;
        if non_zero.get() > MAX_EXTRACTION_CONCURRENCY {
            return Err(ExtractionConcurrencyError::OutOfRange);
        }
        Ok(Self(non_zero))
    }

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }
}

impl FromStr for ExtractionConcurrency {
    type Err = ExtractionConcurrencyError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let parsed = raw
            .trim()
            .parse::<usize>()
            .map_err(|_| ExtractionConcurrencyError::InvalidInteger)?;
        Self::try_new(parsed)
    }
}

impl fmt::Display for ExtractionConcurrency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Validation error for `--extraction-concurrency` and `EXTRACTION_CONCURRENCY`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ExtractionConcurrencyError {
    #[error(
        "extraction concurrency must be a positive integer between 1 and {MAX_EXTRACTION_CONCURRENCY}"
    )]
    InvalidInteger,
    #[error("extraction concurrency must be between 1 and {MAX_EXTRACTION_CONCURRENCY}")]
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

/// Fail-closed refusal reasons that exit with status `3` before connecting or writing.
///
/// Messages must never echo raw URLs, credentials, or ambient env values.
#[derive(Debug, Error)]
pub(crate) enum TargetRefusal {
    #[error("unset {name:?} before running find_unused_sfs_ids")]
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
    #[error("artifact file path {reason}")]
    ArtifactPathCollides { reason: &'static str },
    #[error("{label} must not be a symlink (refusing live or dangling symlink)")]
    ArtifactPathIsSymlink { label: &'static str },
    #[error("{label} must refer to a regular file path")]
    ArtifactPathNotRegularFile { label: &'static str },
    #[error(
        "output file already exists; pass --overwrite to replace --unused-uuids-file (or choose a different path)"
    )]
    OutputFileExists,
    #[error(
        "--overwrite on an existing --unused-uuids-file requires an interactive terminal for confirmation, or pass --yes"
    )]
    NonTtyOverwriteRequiresYes,
    #[error("confirmation was not received; existing output file was not modified")]
    ConfirmationDeclined,
}

/// Configuration errors that fail operationally with status `1` before connecting.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ConfigError {
    #[error("DATABASE_URL is not set (required when --all-mappings-file cache does not exist)")]
    MissingDatabaseUrl,
    #[error("--used-uuids-file does not exist")]
    MissingUsedUuidsFile,
    #[error("--used-uuids-file {reason}")]
    InvalidUsedUuidsFile { reason: &'static str },
    #[error("--all-mappings-file {reason}")]
    InvalidAllMappingsFile { reason: &'static str },
    #[error("--unused-uuids-file {reason}")]
    InvalidUnusedUuidsFile { reason: &'static str },
    #[error("EXTRACTION_CONCURRENCY {0}")]
    InvalidExtractionConcurrency(#[source] ExtractionConcurrencyError),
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

/// Validate a file path string (non-empty, non-whitespace, no NUL/control bytes, has filename).
pub(crate) fn validate_file_path(raw: &str) -> Result<PathBuf, &'static str> {
    if raw.trim().is_empty() {
        return Err("must not be empty");
    }

    if raw.bytes().any(|byte| byte == 0 || byte.is_ascii_control()) {
        return Err("must not contain NUL or control characters");
    }

    let path = PathBuf::from(raw);
    if path.file_name().is_none() {
        return Err("must include a file name");
    }

    Ok(path)
}

/// Resolve `--used-uuids-file` from CLI flag, `USED_UUIDS_FILE`, or default.
pub(crate) fn resolve_used_uuids_file(
    cli_path: Option<&Path>,
    env_path: Option<&str>,
) -> Result<PathBuf, ConfigError> {
    resolve_path_option(cli_path, env_path, DEFAULT_USED_UUIDS_FILE, |reason| {
        ConfigError::InvalidUsedUuidsFile { reason }
    })
}

/// Resolve `--all-mappings-file` from CLI flag, `ALL_MAPPINGS_FILE`, or default.
pub(crate) fn resolve_all_mappings_file(
    cli_path: Option<&Path>,
    env_path: Option<&str>,
) -> Result<PathBuf, ConfigError> {
    resolve_path_option(cli_path, env_path, DEFAULT_ALL_MAPPINGS_FILE, |reason| {
        ConfigError::InvalidAllMappingsFile { reason }
    })
}

/// Resolve `--unused-uuids-file` from CLI flag, `UNUSED_UUIDS_FILE`, or default.
pub(crate) fn resolve_unused_uuids_file(
    cli_path: Option<&Path>,
    env_path: Option<&str>,
) -> Result<PathBuf, ConfigError> {
    resolve_path_option(cli_path, env_path, DEFAULT_UNUSED_UUIDS_FILE, |reason| {
        ConfigError::InvalidUnusedUuidsFile { reason }
    })
}

fn resolve_path_option(
    cli_path: Option<&Path>,
    env_path: Option<&str>,
    default_path: &'static str,
    map_err: impl Fn(&'static str) -> ConfigError,
) -> Result<PathBuf, ConfigError> {
    if let Some(path) = cli_path {
        let raw = path
            .to_str()
            .ok_or_else(|| map_err("must be valid UTF-8"))?;
        return validate_file_path(raw).map_err(map_err);
    }

    match env_path {
        Some(raw) => validate_file_path(raw).map_err(map_err),
        None => Ok(PathBuf::from(default_path)),
    }
}

/// Normalize redundant `.` components so `./a.txt` and `a.txt` compare equal.
fn normalize_lexical_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        if component != Component::CurDir {
            normalized.push(component.as_os_str());
        }
    }
    normalized
}

/// Refuse colliding artifact file paths so outputs never clobber inputs or caches.
pub(crate) fn validate_distinct_paths(
    used_uuids_file: &Path,
    all_mappings_file: &Path,
    unused_uuids_file: &Path,
) -> Result<(), TargetRefusal> {
    let norm_used = normalize_lexical_path(used_uuids_file);
    let norm_mappings = normalize_lexical_path(all_mappings_file);
    let norm_unused = normalize_lexical_path(unused_uuids_file);

    if norm_used == norm_mappings {
        return Err(TargetRefusal::ArtifactPathCollides {
            reason: "--used-uuids-file must be distinct from --all-mappings-file",
        });
    }

    if norm_used == norm_unused {
        return Err(TargetRefusal::ArtifactPathCollides {
            reason: "--used-uuids-file must be distinct from --unused-uuids-file",
        });
    }

    if norm_mappings == norm_unused {
        return Err(TargetRefusal::ArtifactPathCollides {
            reason: "--all-mappings-file must be distinct from --unused-uuids-file",
        });
    }

    Ok(())
}

/// Resolve extraction concurrency from `--extraction-concurrency`, `EXTRACTION_CONCURRENCY`, or default (`100`).
pub(crate) fn resolve_extraction_concurrency(
    cli_value: Option<ExtractionConcurrency>,
    env_value: Option<&str>,
) -> Result<ExtractionConcurrency, ConfigError> {
    if let Some(value) = cli_value {
        return Ok(value);
    }

    match env_value {
        Some(raw) => raw
            .parse::<ExtractionConcurrency>()
            .map_err(ConfigError::InvalidExtractionConcurrency),
        None => Ok(ExtractionConcurrency::DEFAULT),
    }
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
