use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt;
use std::net::Ipv4Addr;
use std::num::NonZeroUsize;
use std::str::FromStr;

use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use thiserror::Error;
use url::{Host, Url};

const DEFAULT_POSTGRES_PORT: u16 = 5432;

/// Maximum concurrent users allowed to bound PostgreSQL connection usage.
pub(crate) const MAX_CONCURRENCY: usize = 50;

/// What the per-link signal flag pass does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackfillMode {
    /// Read-only verification: count threads whose `is_signal` disagrees with the heuristic (default).
    Verify,
    /// Write pass (`--execute`): flag matching threads true; never clears existing true flags.
    SetTrueOnly,
    /// Write pass (`--execute --full-recompute`): clear + re-set per link in one transaction.
    FullRecompute,
}

impl BackfillMode {
    pub(crate) const fn is_write(self) -> bool {
        match self {
            Self::Verify => false,
            Self::SetTrueOnly | Self::FullRecompute => true,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Verify => "verify",
            Self::SetTrueOnly => "set-true-only",
            Self::FullRecompute => "full-recompute",
        }
    }
}

/// Bounded user concurrency (`1..=50`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Concurrency(NonZeroUsize);

impl Concurrency {
    pub(crate) const ONE: Self = Self(NonZeroUsize::MIN);

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }
}

impl Default for Concurrency {
    fn default() -> Self {
        Self::ONE
    }
}

impl fmt::Display for Concurrency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Argument parsing error for `--concurrency`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ConcurrencyParseError {
    #[error("concurrency must be an integer between 1 and {MAX_CONCURRENCY}")]
    Invalid,
}

/// Parse a bounded concurrency value in `1..=50`.
pub(crate) fn parse_concurrency(raw: &str) -> Result<Concurrency, ConcurrencyParseError> {
    let trimmed = raw.trim();
    let parsed = trimmed
        .parse::<usize>()
        .map_err(|_| ConcurrencyParseError::Invalid)?;

    if parsed == 0 || parsed > MAX_CONCURRENCY {
        return Err(ConcurrencyParseError::Invalid);
    }

    let non_zero = NonZeroUsize::new(parsed).ok_or(ConcurrencyParseError::Invalid)?;
    Ok(Concurrency(non_zero))
}

/// Validated user scope for a signal-flag backfill run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UserSelection {
    All,
    Ids(Vec<MacroUserIdStr<'static>>),
}

impl UserSelection {
    /// Sanitized scope summary for stderr prompts (never echoes raw macro IDs or emails).
    pub(crate) fn confirmation_scope(&self) -> String {
        match self {
            Self::All => "all users".to_owned(),
            Self::Ids(ids) if ids.len() == 1 => "1 macro ID".to_owned(),
            Self::Ids(ids) => format!("{} macro IDs", ids.len()),
        }
    }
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
/// Messages must never echo raw URLs, credentials, email addresses, or ambient secret values.
#[derive(Debug, Error)]
pub(crate) enum TargetRefusal {
    #[error("--execute requires an interactive terminal for confirmation, or pass --yes")]
    NonTtyExecuteRequiresYes,
    #[error("confirmation was not received; no signal flags were updated")]
    ConfirmationDeclined,
    #[error("unset {name:?} before running backfill_signal_flags")]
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
    #[error(
        "nothing to backfill: pass --macro-id <MACRO_USER_ID> (or MACRO_IDS) or --all-users with --execute; omit --execute for a dry run"
    )]
    ExecuteRequiresUserSelection,
    #[error("PostgreSQL URL {reason}")]
    InvalidPostgresUrl { reason: &'static str },
}

/// Configuration errors that fail operationally with status `1` before connecting.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ConfigError {
    #[error("DATABASE_URL is not set")]
    MissingDatabaseUrl,
    #[error("MACRO_IDS contains an invalid macro user ID at entry {position}")]
    InvalidMacroIdInEnv { position: usize },
    #[error("CONCURRENCY must be an integer between 1 and {MAX_CONCURRENCY}")]
    InvalidConcurrencyEnv,
}

/// Distinguishes safety refusals (exit 3) from malformed env configuration (exit 1).
#[derive(Debug)]
pub(crate) enum UserSelectionError {
    Refusal(TargetRefusal),
    Config(ConfigError),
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
        if name.starts_with("PG") || name.as_ref() == "LOG_SENSITIVE_BODIES" {
            return Err(TargetRefusal::AmbientOverride {
                name: name.into_owned(),
            });
        }
    }

    Ok(())
}

/// Resolve concurrency from `--concurrency`, falling back to `CONCURRENCY`, defaulting to 1.
pub(crate) fn resolve_concurrency(
    cli_concurrency: Option<Concurrency>,
    env_concurrency: Option<&str>,
) -> Result<Concurrency, ConfigError> {
    if let Some(concurrency) = cli_concurrency {
        return Ok(concurrency);
    }

    let Some(raw) = env_concurrency else {
        return Ok(Concurrency::default());
    };

    parse_concurrency(raw).map_err(|_| ConfigError::InvalidConcurrencyEnv)
}

/// Resolve which users a signal-flag backfill run visits.
///
/// CLI `--macro-id` / `--all-users` override the `MACRO_IDS` environment fallback.
/// A write run (`--execute`) requires explicit user selection and refuses a bare invocation;
/// a dry run without `--macro-id` scans every user with an email link.
pub(crate) fn resolve_user_selection(
    cli_macro_ids: &[MacroUserIdStr<'static>],
    cli_all_users: bool,
    env_macro_ids: Option<&str>,
    mode: BackfillMode,
) -> Result<UserSelection, UserSelectionError> {
    if !cli_macro_ids.is_empty() {
        return Ok(UserSelection::Ids(deduplicate_macro_ids(
            cli_macro_ids.iter().cloned(),
        )));
    }

    if cli_all_users {
        return Ok(UserSelection::All);
    }

    if let Some(raw_ids) = env_macro_ids {
        let parsed = parse_env_macro_ids(raw_ids).map_err(UserSelectionError::Config)?;
        return Ok(UserSelection::Ids(parsed));
    }

    if mode.is_write() {
        Err(UserSelectionError::Refusal(
            TargetRefusal::ExecuteRequiresUserSelection,
        ))
    } else {
        Ok(UserSelection::All)
    }
}

fn parse_env_macro_ids(raw: &str) -> Result<Vec<MacroUserIdStr<'static>>, ConfigError> {
    let mut parsed = Vec::new();
    for (index, entry) in raw.split(',').enumerate() {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            return Err(ConfigError::InvalidMacroIdInEnv {
                position: index + 1,
            });
        }

        let id = MacroUserIdStr::try_from(trimmed.to_owned()).map_err(|_| {
            ConfigError::InvalidMacroIdInEnv {
                position: index + 1,
            }
        })?;
        parsed.push(id);
    }

    Ok(deduplicate_macro_ids(parsed))
}

pub(crate) fn deduplicate_macro_ids(
    ids: impl IntoIterator<Item = MacroUserIdStr<'static>>,
) -> Vec<MacroUserIdStr<'static>> {
    let mut seen = HashSet::new();
    let mut unique = Vec::new();

    for id in ids {
        if seen.insert(id.clone()) {
            unique.push(id);
        }
    }

    unique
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

fn is_local_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_unspecified() || ip.octets()[0] == 0
}

fn is_numeric_ipv4_part(part: &str) -> bool {
    if part.is_empty() {
        return false;
    }

    if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
        return !hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }

    part.bytes().all(|byte| byte.is_ascii_digit())
}

/// Detects shorthand or non-canonical IPv4 hostnames (`127.1`, `127.0.1`, `2130706433`,
/// `0x7f000001`, `0177.0.0.1`, `0.0`, etc.) that `Ipv4Addr::from_str` does not parse
/// but system resolvers may interpret as loopback or unspecified addresses.
fn is_shorthand_or_non_canonical_ipv4(normalized: &str) -> bool {
    let parts: Vec<&str> = normalized.split('.').collect();
    (1..=4).contains(&parts.len()) && parts.iter().all(|part| is_numeric_ipv4_part(part))
}

fn validate_non_loopback_host(host: Option<Host<&str>>) -> Result<String, &'static str> {
    let Some(host) = host else {
        return Err("must specify a remote host");
    };

    match host {
        Host::Ipv4(ip) => {
            if is_local_ipv4(ip) {
                return Err("must not target loopback or unspecified addresses");
            }
            Ok(ip.to_string())
        }
        Host::Ipv6(ip) => {
            let mapped_local = ip.to_ipv4_mapped().is_some_and(is_local_ipv4);
            if ip.is_loopback() || ip.is_unspecified() || mapped_local {
                return Err("must not target loopback or unspecified addresses");
            }
            Ok(ip.to_string())
        }
        Host::Domain(domain) => {
            if domain.is_empty()
                || domain.contains('%')
                || domain.contains(',')
                || domain.starts_with('/')
                || domain.starts_with('.')
                || domain.contains("..")
            {
                return Err("must target a single remote host");
            }

            let normalized = domain.trim_end_matches('.');
            let lower = normalized.to_ascii_lowercase();
            if normalized.is_empty()
                || lower == "localhost"
                || lower.ends_with(".localhost")
                || lower == "localhost.localdomain"
                || lower.ends_with(".localhost.localdomain")
                || lower == "localstack"
            {
                return Err("must not target a local or loopback host");
            }

            if let Ok(ip) = normalized.parse::<Ipv4Addr>() {
                if is_local_ipv4(ip) {
                    return Err("must not target loopback or unspecified addresses");
                }
                return Ok(ip.to_string());
            }

            if is_shorthand_or_non_canonical_ipv4(normalized) {
                return Err("must not use shorthand or non-canonical IPv4 hostnames");
            }

            Ok(domain.to_owned())
        }
    }
}

fn has_env_token(label: &str, token: &str) -> bool {
    label
        .split(['-', '_'])
        .any(|segment| segment.eq_ignore_ascii_case(token))
}

fn validate_remote_postgres_host(
    environment: Environment,
    host: Option<Host<&str>>,
) -> Result<String, &'static str> {
    let resolved = validate_non_loopback_host(host)?;

    match environment {
        Environment::Develop => {
            if resolved
                .split('.')
                .any(|label| has_env_token(label, "prod") || has_env_token(label, "prd"))
            {
                return Err("host appears to target production while --env dev was selected");
            }
        }
        Environment::Production => {
            if resolved.split('.').any(|label| has_env_token(label, "dev")) {
                return Err("host appears to target dev while --env prod was selected");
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
