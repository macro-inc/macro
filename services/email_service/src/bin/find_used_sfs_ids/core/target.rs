use std::ffi::OsString;
use std::fmt;
use std::net::Ipv4Addr;
use std::num::NonZeroUsize;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use macro_env::Environment;
use service_urls::StaticFileServiceUrl;
use thiserror::Error;
use url::{Host, Url};

const DEFAULT_POSTGRES_PORT: u16 = 5432;
pub(crate) const DEFAULT_MESSAGE_IDS_FILE: &str = "message_ids.txt";
pub(crate) const DEFAULT_USED_UUIDS_FILE: &str = "used_sfs_uuids.txt";
pub(crate) const DEFAULT_FETCH_BATCH_SIZE: usize = 1000;
pub(crate) const MAX_FETCH_BATCH_SIZE: usize = 10_000;
pub(crate) const DEFAULT_PROGRESS_BATCH_SIZE: usize = 1000;
pub(crate) const MAX_PROGRESS_BATCH_SIZE: usize = 100_000;
pub(crate) const DEFAULT_PREFETCH_BATCHES: usize = 2;
pub(crate) const MAX_PREFETCH_BATCHES: usize = 64;

const DEFAULT_FETCH_BATCH_SIZE_NONZERO: NonZeroUsize =
    match NonZeroUsize::new(DEFAULT_FETCH_BATCH_SIZE) {
        Some(value) => value,
        None => NonZeroUsize::MIN,
    };

const DEFAULT_PROGRESS_BATCH_SIZE_NONZERO: NonZeroUsize =
    match NonZeroUsize::new(DEFAULT_PROGRESS_BATCH_SIZE) {
        Some(value) => value,
        None => NonZeroUsize::MIN,
    };

const DEFAULT_PREFETCH_BATCHES_NONZERO: NonZeroUsize =
    match NonZeroUsize::new(DEFAULT_PREFETCH_BATCHES) {
        Some(value) => value,
        None => NonZeroUsize::MIN,
    };

/// Bounded database fetch batch size (`1..=10000`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FetchBatchSize(NonZeroUsize);

impl FetchBatchSize {
    pub(crate) const DEFAULT: Self = Self(DEFAULT_FETCH_BATCH_SIZE_NONZERO);

    pub(crate) fn try_new(value: usize) -> Result<Self, FetchBatchSizeError> {
        let non_zero = NonZeroUsize::new(value).ok_or(FetchBatchSizeError::OutOfRange)?;
        if non_zero.get() > MAX_FETCH_BATCH_SIZE {
            return Err(FetchBatchSizeError::OutOfRange);
        }
        Ok(Self(non_zero))
    }

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }
}

impl FromStr for FetchBatchSize {
    type Err = FetchBatchSizeError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let parsed = raw
            .trim()
            .parse::<usize>()
            .map_err(|_| FetchBatchSizeError::InvalidInteger)?;
        Self::try_new(parsed)
    }
}

impl fmt::Display for FetchBatchSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Validation error for `--fetch-batch-size` and `FETCH_BATCH_SIZE`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum FetchBatchSizeError {
    #[error("fetch batch size must be a positive integer between 1 and {MAX_FETCH_BATCH_SIZE}")]
    InvalidInteger,
    #[error("fetch batch size must be between 1 and {MAX_FETCH_BATCH_SIZE}")]
    OutOfRange,
}

/// Bounded progress reporting interval (`1..=100000`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProgressBatchSize(NonZeroUsize);

impl ProgressBatchSize {
    pub(crate) const DEFAULT: Self = Self(DEFAULT_PROGRESS_BATCH_SIZE_NONZERO);

    pub(crate) fn try_new(value: usize) -> Result<Self, ProgressBatchSizeError> {
        let non_zero = NonZeroUsize::new(value).ok_or(ProgressBatchSizeError::OutOfRange)?;
        if non_zero.get() > MAX_PROGRESS_BATCH_SIZE {
            return Err(ProgressBatchSizeError::OutOfRange);
        }
        Ok(Self(non_zero))
    }

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }
}

impl FromStr for ProgressBatchSize {
    type Err = ProgressBatchSizeError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let parsed = raw
            .trim()
            .parse::<usize>()
            .map_err(|_| ProgressBatchSizeError::InvalidInteger)?;
        Self::try_new(parsed)
    }
}

impl fmt::Display for ProgressBatchSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Validation error for `--progress-batch-size`, `--batch-size`, and `BATCH_SIZE`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ProgressBatchSizeError {
    #[error(
        "progress batch size must be a positive integer between 1 and {MAX_PROGRESS_BATCH_SIZE}"
    )]
    InvalidInteger,
    #[error("progress batch size must be between 1 and {MAX_PROGRESS_BATCH_SIZE}")]
    OutOfRange,
}

/// Bounded number of DB batches to prefetch concurrently (`1..=64`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PrefetchBatches(NonZeroUsize);

impl PrefetchBatches {
    pub(crate) const DEFAULT: Self = Self(DEFAULT_PREFETCH_BATCHES_NONZERO);

    pub(crate) fn try_new(value: usize) -> Result<Self, PrefetchBatchesError> {
        let non_zero = NonZeroUsize::new(value).ok_or(PrefetchBatchesError::OutOfRange)?;
        if non_zero.get() > MAX_PREFETCH_BATCHES {
            return Err(PrefetchBatchesError::OutOfRange);
        }
        Ok(Self(non_zero))
    }

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }
}

impl FromStr for PrefetchBatches {
    type Err = PrefetchBatchesError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let parsed = raw
            .trim()
            .parse::<usize>()
            .map_err(|_| PrefetchBatchesError::InvalidInteger)?;
        Self::try_new(parsed)
    }
}

impl fmt::Display for PrefetchBatches {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Validation error for `--prefetch-batches` and `PREFETCH_BATCHES`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum PrefetchBatchesError {
    #[error("prefetch batches must be a positive integer between 1 and {MAX_PREFETCH_BATCHES}")]
    InvalidInteger,
    #[error("prefetch batches must be between 1 and {MAX_PREFETCH_BATCHES}")]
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

/// Validated Static File Service `HOST[:PORT]` bound to the selected environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValidatedSfsDomain {
    domain: String,
    has_explicit_port: bool,
}

impl ValidatedSfsDomain {
    pub(crate) fn as_str(&self) -> &str {
        &self.domain
    }

    pub(crate) const fn has_explicit_port(&self) -> bool {
        self.has_explicit_port
    }
}

impl fmt::Display for ValidatedSfsDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.domain)
    }
}

/// Fail-closed refusal reasons that exit with status `3` before connecting or writing.
///
/// Messages must never echo raw URLs, credentials, or ambient env values.
#[derive(Debug, Error)]
pub(crate) enum TargetRefusal {
    #[error("unset {name:?} before running find_used_sfs_ids")]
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
    #[error("SFS domain {reason}")]
    InvalidSfsDomain { reason: &'static str },
    #[error("output file path {reason}")]
    OutputPathCollides { reason: &'static str },
    #[error("{label} must not be a symlink (refusing live or dangling symlink)")]
    OutputPathIsSymlink { label: &'static str },
    #[error("{label} must refer to a regular file path")]
    OutputPathNotRegularFile { label: &'static str },
    #[error(
        "output file already exists; pass --overwrite to replace --used-uuids-file (or choose a different path)"
    )]
    OutputFileExists,
    #[error(
        "--overwrite on an existing --used-uuids-file requires an interactive terminal for confirmation, or pass --yes"
    )]
    NonTtyOverwriteRequiresYes,
    #[error("confirmation was not received; existing output file was not modified")]
    ConfirmationDeclined,
}

/// Configuration errors that fail operationally with status `1` before connecting.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ConfigError {
    #[error("DATABASE_URL is not set")]
    MissingDatabaseUrl,
    #[error("--message-ids-file {reason}")]
    InvalidMessageIdsFile { reason: &'static str },
    #[error("--used-uuids-file {reason}")]
    InvalidUsedUuidsFile { reason: &'static str },
    #[error("FETCH_BATCH_SIZE {0}")]
    InvalidFetchBatchSize(#[source] FetchBatchSizeError),
    #[error("BATCH_SIZE {0}")]
    InvalidProgressBatchSize(#[source] ProgressBatchSizeError),
    #[error("PREFETCH_BATCHES {0}")]
    InvalidPrefetchBatches(#[source] PrefetchBatchesError),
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

/// Resolve `--message-ids-file` from CLI flag, `MESSAGE_IDS_FILE`, or default.
pub(crate) fn resolve_message_ids_file(
    cli_path: Option<&Path>,
    env_path: Option<&str>,
) -> Result<PathBuf, ConfigError> {
    if let Some(path) = cli_path {
        let raw = path.to_str().ok_or(ConfigError::InvalidMessageIdsFile {
            reason: "must be valid UTF-8",
        })?;
        return validate_file_path(raw)
            .map_err(|reason| ConfigError::InvalidMessageIdsFile { reason });
    }

    match env_path {
        Some(raw) => {
            validate_file_path(raw).map_err(|reason| ConfigError::InvalidMessageIdsFile { reason })
        }
        None => Ok(PathBuf::from(DEFAULT_MESSAGE_IDS_FILE)),
    }
}

/// Resolve `--used-uuids-file` from CLI flag, `USED_UUIDS_FILE`, or default.
pub(crate) fn resolve_used_uuids_file(
    cli_path: Option<&Path>,
    env_path: Option<&str>,
) -> Result<PathBuf, ConfigError> {
    if let Some(path) = cli_path {
        let raw = path.to_str().ok_or(ConfigError::InvalidUsedUuidsFile {
            reason: "must be valid UTF-8",
        })?;
        return validate_file_path(raw)
            .map_err(|reason| ConfigError::InvalidUsedUuidsFile { reason });
    }

    match env_path {
        Some(raw) => {
            validate_file_path(raw).map_err(|reason| ConfigError::InvalidUsedUuidsFile { reason })
        }
        None => Ok(PathBuf::from(DEFAULT_USED_UUIDS_FILE)),
    }
}

/// Derive the resume checkpoint file path next to `message_ids_file`.
///
/// Uses `<stem>.processed` to match existing resume files (e.g. `message_ids.txt` ->
/// `message_ids.processed`), and appends `.processed` if the input already ends in `.processed`.
pub(crate) fn derive_processed_file_path(message_ids_file: &Path) -> PathBuf {
    let already_processed_ext = message_ids_file
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("processed"));

    if already_processed_ext {
        let mut os_name = message_ids_file.as_os_str().to_os_string();
        os_name.push(".processed");
        PathBuf::from(os_name)
    } else {
        message_ids_file.with_extension("processed")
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

/// Refuse colliding artifact file paths so outputs never clobber inputs or checkpoints.
pub(crate) fn validate_distinct_paths(
    message_ids_file: &Path,
    used_uuids_file: &Path,
    processed_file: &Path,
) -> Result<(), TargetRefusal> {
    let norm_messages = normalize_lexical_path(message_ids_file);
    let norm_used = normalize_lexical_path(used_uuids_file);
    let norm_processed = normalize_lexical_path(processed_file);

    if norm_used == norm_messages {
        return Err(TargetRefusal::OutputPathCollides {
            reason: "--used-uuids-file must be distinct from --message-ids-file",
        });
    }

    if norm_used == norm_processed {
        return Err(TargetRefusal::OutputPathCollides {
            reason: "--used-uuids-file must be distinct from the resume checkpoint file",
        });
    }

    if norm_messages == norm_processed {
        return Err(TargetRefusal::OutputPathCollides {
            reason: "--message-ids-file must be distinct from the resume checkpoint file",
        });
    }

    Ok(())
}

/// Resolve fetch batch size from `--fetch-batch-size`, `FETCH_BATCH_SIZE`, or default (`1000`).
pub(crate) fn resolve_fetch_batch_size(
    cli_value: Option<FetchBatchSize>,
    env_value: Option<&str>,
) -> Result<FetchBatchSize, ConfigError> {
    if let Some(value) = cli_value {
        return Ok(value);
    }

    match env_value {
        Some(raw) => raw
            .parse::<FetchBatchSize>()
            .map_err(ConfigError::InvalidFetchBatchSize),
        None => Ok(FetchBatchSize::DEFAULT),
    }
}

/// Resolve progress batch size from `--progress-batch-size`, `BATCH_SIZE`, or default (`1000`).
pub(crate) fn resolve_progress_batch_size(
    cli_value: Option<ProgressBatchSize>,
    env_value: Option<&str>,
) -> Result<ProgressBatchSize, ConfigError> {
    if let Some(value) = cli_value {
        return Ok(value);
    }

    match env_value {
        Some(raw) => raw
            .parse::<ProgressBatchSize>()
            .map_err(ConfigError::InvalidProgressBatchSize),
        None => Ok(ProgressBatchSize::DEFAULT),
    }
}

/// Resolve prefetch batches from `--prefetch-batches`, `PREFETCH_BATCHES`, or default (`2`).
pub(crate) fn resolve_prefetch_batches(
    cli_value: Option<PrefetchBatches>,
    env_value: Option<&str>,
) -> Result<PrefetchBatches, ConfigError> {
    if let Some(value) = cli_value {
        return Ok(value);
    }

    match env_value {
        Some(raw) => raw
            .parse::<PrefetchBatches>()
            .map_err(ConfigError::InvalidPrefetchBatches),
        None => Ok(PrefetchBatches::DEFAULT),
    }
}

/// Derive the default `HOST[:PORT]` for `environment` from `StaticFileServiceUrl`.
pub(crate) fn default_sfs_domain_for_environment(
    environment: Environment,
) -> Result<ValidatedSfsDomain, TargetRefusal> {
    let default_url = StaticFileServiceUrl::default_for_environment(environment);
    let parsed = Url::parse(default_url.as_str()).map_err(|_| TargetRefusal::InvalidSfsDomain {
        reason: "default service URL could not be parsed",
    })?;

    let host_str = parsed.host_str().ok_or(TargetRefusal::InvalidSfsDomain {
        reason: "default service URL has no host",
    })?;

    let authority = match parsed.port() {
        Some(port) => format!("{host_str}:{port}"),
        None => host_str.to_owned(),
    };

    validate_sfs_domain(environment, &authority)
}

/// Resolve and validate the SFS domain from `--sfs-domain`, `SFS_DOMAIN`, or `StaticFileServiceUrl`.
pub(crate) fn resolve_sfs_domain(
    environment: Environment,
    cli_sfs_domain: Option<&str>,
    env_sfs_domain: Option<&str>,
) -> Result<ValidatedSfsDomain, TargetRefusal> {
    if let Some(raw) = cli_sfs_domain {
        return validate_sfs_domain(environment, raw);
    }

    if let Some(raw) = env_sfs_domain {
        return validate_sfs_domain(environment, raw);
    }

    default_sfs_domain_for_environment(environment)
}

/// Validate a `HOST[:PORT]` SFS domain strictly against `environment`.
pub(crate) fn validate_sfs_domain(
    environment: Environment,
    raw: &str,
) -> Result<ValidatedSfsDomain, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidSfsDomain { reason };

    if raw.is_empty() {
        return Err(err("must not be empty"));
    }

    if raw.chars().any(char::is_whitespace) {
        return Err(err("must not contain whitespace"));
    }

    if raw.bytes().any(|byte| byte == 0 || byte.is_ascii_control()) {
        return Err(err("must not contain NUL or control characters"));
    }

    if raw.contains("://") {
        return Err(err("must be HOST[:PORT] without a URL scheme"));
    }

    if raw.contains('/')
        || raw.contains('\\')
        || raw.contains('?')
        || raw.contains('#')
        || raw.contains('@')
        || raw.contains('%')
        || raw.contains(',')
    {
        return Err(err(
            "must be HOST[:PORT] without paths, queries, fragments, or userinfo",
        ));
    }

    let (raw_host, explicit_port) = split_host_and_optional_port(raw).map_err(err)?;

    let synthetic = format!("https://{raw}");
    let url = Url::parse(&synthetic).map_err(|_| err("is not a valid HOST[:PORT]"))?;

    if !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(err("must be HOST[:PORT] only"));
    }

    // WHATWG https:// normalizes shorthand IPv4 (like 127.1 or 2130706433) into Host::Ipv4.
    if let Some(Host::Ipv4(ip)) = url.host()
        && raw_host != ip.to_string()
    {
        return Err(err(
            "must not use shorthand or non-canonical IPv4 addresses",
        ));
    }

    match environment {
        Environment::Local => {
            validate_loopback_host(url.host()).map_err(err)?;
        }
        Environment::Develop | Environment::Production => {
            validate_remote_sfs_host(environment, url.host()).map_err(err)?;
        }
    }

    let host_str = url.host_str().ok_or(err("must specify a host"))?;
    let canonical_domain = match explicit_port {
        Some(port) => format!("{host_str}:{port}"),
        None => host_str.to_owned(),
    };

    Ok(ValidatedSfsDomain {
        domain: canonical_domain,
        has_explicit_port: explicit_port.is_some(),
    })
}

fn split_host_and_optional_port(raw: &str) -> Result<(&str, Option<u16>), &'static str> {
    if raw.starts_with('[') {
        let Some(close_idx) = raw.find(']') else {
            return Err("contains an unclosed IPv6 bracket");
        };
        let host = &raw[..=close_idx];
        let rest = &raw[close_idx + 1..];
        if rest.is_empty() {
            return Ok((host, None));
        }
        let Some(port_str) = rest.strip_prefix(':') else {
            return Err("has unexpected trailing characters after IPv6 host");
        };
        let port = parse_canonical_port(port_str)?;
        return Ok((host, Some(port)));
    }

    if let Some((host, port_str)) = raw.split_once(':') {
        if port_str.contains(':') {
            return Err("must bracket IPv6 literals and specify at most one port");
        }
        if host.is_empty() {
            return Err("must specify a host before the port");
        }
        let port = parse_canonical_port(port_str)?;
        return Ok((host, Some(port)));
    }

    Ok((raw, None))
}

fn parse_canonical_port(port_str: &str) -> Result<u16, &'static str> {
    if port_str.is_empty() || !port_str.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("must use a valid numeric TCP port");
    }

    let port = port_str
        .parse::<u16>()
        .map_err(|_| "must use a valid TCP port (1..=65535)")?;

    if port == 0 || port.to_string() != port_str {
        return Err("must use a canonical non-zero TCP port");
    }

    Ok(port)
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
