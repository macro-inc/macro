use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt;
use std::net::Ipv4Addr;
use std::num::NonZeroUsize;
use std::str::FromStr;

use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use service_urls::DocumentStorageServiceUrl;
use thiserror::Error;
use url::{Host, Url};

const DEFAULT_POSTGRES_PORT: u16 = 5432;

/// Default concurrent attachment uploads per user.
pub(crate) const DEFAULT_UPLOAD_CONCURRENCY: usize = 10;

/// Maximum concurrent attachment uploads allowed per user.
pub(crate) const MAX_UPLOAD_CONCURRENCY: usize = 100;

const DEFAULT_UPLOAD_CONCURRENCY_NONZERO: NonZeroUsize =
    match NonZeroUsize::new(DEFAULT_UPLOAD_CONCURRENCY) {
        Some(value) => value,
        None => NonZeroUsize::MIN,
    };

/// Execution mode for the attachment backfill CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackfillMode {
    /// Read-only dry run: query PostgreSQL for pending attachments only (default).
    DryRun,
    /// Live backfill (`--execute`): download from Gmail and upload to DSS.
    Execute,
}

impl BackfillMode {
    pub(crate) const fn is_write(self) -> bool {
        match self {
            Self::DryRun => false,
            Self::Execute => true,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::DryRun => "dry-run",
            Self::Execute => "execute",
        }
    }
}

/// Bounded per-user upload concurrency (`1..=100`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UploadConcurrency(NonZeroUsize);

impl UploadConcurrency {
    pub(crate) const DEFAULT: Self = Self(DEFAULT_UPLOAD_CONCURRENCY_NONZERO);

    pub(crate) fn try_new(value: usize) -> Result<Self, UploadConcurrencyParseError> {
        let non_zero = NonZeroUsize::new(value).ok_or(UploadConcurrencyParseError::Invalid)?;
        if non_zero.get() > MAX_UPLOAD_CONCURRENCY {
            return Err(UploadConcurrencyParseError::Invalid);
        }

        Ok(Self(non_zero))
    }

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }
}

impl Default for UploadConcurrency {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl fmt::Display for UploadConcurrency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Argument parsing error for `--upload-concurrency`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum UploadConcurrencyParseError {
    #[error("upload concurrency must be an integer between 1 and {MAX_UPLOAD_CONCURRENCY}")]
    Invalid,
}

/// Parse a bounded upload concurrency value in `1..=100`.
pub(crate) fn parse_upload_concurrency(
    raw: &str,
) -> Result<UploadConcurrency, UploadConcurrencyParseError> {
    let trimmed = raw.trim();
    let parsed = trimmed
        .parse::<usize>()
        .map_err(|_| UploadConcurrencyParseError::Invalid)?;
    UploadConcurrency::try_new(parsed)
}

/// Sanitized user-count scope summary for stderr prompts (never echoes raw macro IDs or emails).
pub(crate) fn confirmation_scope(macro_ids: &[MacroUserIdStr<'static>]) -> String {
    if macro_ids.len() == 1 {
        "1 macro ID".to_owned()
    } else {
        format!("{} macro IDs", macro_ids.len())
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

/// Validated Document Storage Service base URL bound to the selected environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValidatedDssUrl(String);

impl ValidatedDssUrl {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Validated FusionAuth base URL bound to the selected environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValidatedFusionauthBaseUrl(String);

impl ValidatedFusionauthBaseUrl {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Redacted internal auth key for DSS with `[REDACTED]` `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct InternalAuthKey(String);

impl InternalAuthKey {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for InternalAuthKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("InternalAuthKey([REDACTED])")
    }
}

/// Redacted FusionAuth API key with `[REDACTED]` `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct FusionauthApiKey(String);

impl FusionauthApiKey {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for FusionauthApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FusionauthApiKey([REDACTED])")
    }
}

/// Redacted Gmail OAuth2 client secret with `[REDACTED]` `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct GmailClientSecret(String);

impl GmailClientSecret {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for GmailClientSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GmailClientSecret([REDACTED])")
    }
}

/// Redacted FusionAuth identity provider ID with `[REDACTED]` `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct FusionauthIdentityProviderId(String);

impl FusionauthIdentityProviderId {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for FusionauthIdentityProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FusionauthIdentityProviderId([REDACTED])")
    }
}

/// Redacted Gmail OAuth2 client ID with `[REDACTED]` `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct GmailClientId(String);

impl GmailClientId {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for GmailClientId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GmailClientId([REDACTED])")
    }
}

/// Redacted Gmail OAuth2 access token with `[REDACTED]` `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct GmailAccessToken(String);

impl GmailAccessToken {
    pub(crate) fn try_new(raw: String) -> Result<Self, &'static str> {
        validate_secret_value(&raw)?;
        Ok(Self(raw))
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for GmailAccessToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GmailAccessToken([REDACTED])")
    }
}

/// Fail-closed refusal reasons that exit with status `3` before connecting or writing.
///
/// Messages must never echo raw URLs, credentials, secrets, email addresses, or ambient values.
#[derive(Debug, Error)]
pub(crate) enum TargetRefusal {
    #[error("--execute requires an interactive terminal for confirmation, or pass --yes")]
    NonTtyExecuteRequiresYes,
    #[error("confirmation was not received; no attachments were uploaded")]
    ConfirmationDeclined,
    #[error("unset {name:?} before running backfill_gmail_attachments")]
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
    #[error("DSS URL {reason}")]
    InvalidDssUrl { reason: &'static str },
    #[error("FusionAuth base URL {reason}")]
    InvalidFusionauthBaseUrl { reason: &'static str },
    #[error("INTERNAL_AUTH_KEY {reason}")]
    InvalidInternalAuthKey { reason: &'static str },
    #[error("FUSIONAUTH_API_KEY {reason}")]
    InvalidFusionauthApiKey { reason: &'static str },
    #[error("GMAIL_CLIENT_SECRET {reason}")]
    InvalidGmailClientSecret { reason: &'static str },
    #[error("FUSIONAUTH_IDENTITY_PROVIDER_ID {reason}")]
    InvalidFusionauthIdentityProviderId { reason: &'static str },
    #[error("GMAIL_CLIENT_ID {reason}")]
    InvalidGmailClientId { reason: &'static str },
}

/// Configuration errors that fail operationally with status `1` before connecting.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ConfigError {
    #[error("DATABASE_URL is not set")]
    MissingDatabaseUrl,
    #[error("no macro user IDs provided: pass --macro-id <MACRO_USER_ID> or set MACRO_IDS")]
    MissingMacroIds,
    #[error("MACRO_IDS contains an invalid macro user ID at entry {position}")]
    InvalidMacroIdInEnv { position: usize },
    #[error("UPLOAD_CONCURRENCY must be an integer between 1 and {MAX_UPLOAD_CONCURRENCY}")]
    InvalidUploadConcurrencyEnv,
    #[error("INTERNAL_AUTH_KEY is not set (required with --execute)")]
    MissingInternalAuthKey,
    #[error("FUSIONAUTH_BASE_URL or --fusionauth-base-url is not set (required with --execute)")]
    MissingFusionauthBaseUrl,
    #[error("FUSIONAUTH_API_KEY is not set (required with --execute)")]
    MissingFusionauthApiKey,
    #[error("FUSIONAUTH_IDENTITY_PROVIDER_ID is not set (required with --execute)")]
    MissingFusionauthIdentityProviderId,
    #[error("GMAIL_CLIENT_ID is not set (required with --execute)")]
    MissingGmailClientId,
    #[error("GMAIL_CLIENT_SECRET is not set (required with --execute)")]
    MissingGmailClientSecret,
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

const FORBIDDEN_AMBIENT_VARS: &[&str] = &[
    "LOG_SENSITIVE_BODIES",
    "OVERRIDE_GMAIL_API_URL",
    "OVERRIDE_GOOGLE_OAUTH_TOKEN_URL",
    "OVERRIDE_GOOGLE_PEOPLE_API_URL",
    "OVERRIDE_GOOGLE_OAUTH_CERTS_URL",
];

/// Refuse ambient `PG*` variables, `LOG_SENSITIVE_BODIES`, and unvalidated Google/Gmail URL overrides.
pub(crate) fn validate_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
) -> Result<(), TargetRefusal> {
    for key in keys {
        let name = key.to_string_lossy();
        if name.starts_with("PG") || FORBIDDEN_AMBIENT_VARS.contains(&name.as_ref()) {
            return Err(TargetRefusal::AmbientOverride {
                name: name.into_owned(),
            });
        }
    }

    Ok(())
}

/// Resolve upload concurrency from `--upload-concurrency`, falling back to `UPLOAD_CONCURRENCY`, defaulting to 10.
pub(crate) fn resolve_upload_concurrency(
    cli_concurrency: Option<UploadConcurrency>,
    env_concurrency: Option<&str>,
) -> Result<UploadConcurrency, ConfigError> {
    if let Some(concurrency) = cli_concurrency {
        return Ok(concurrency);
    }

    let Some(raw) = env_concurrency else {
        return Ok(UploadConcurrency::DEFAULT);
    };

    parse_upload_concurrency(raw).map_err(|_| ConfigError::InvalidUploadConcurrencyEnv)
}

/// Resolve macro user IDs from `--macro-id` or the `MACRO_IDS` environment fallback, rejecting an empty list.
pub(crate) fn resolve_macro_ids(
    cli_macro_ids: &[MacroUserIdStr<'static>],
    env_macro_ids: Option<&str>,
) -> Result<Vec<MacroUserIdStr<'static>>, ConfigError> {
    if !cli_macro_ids.is_empty() {
        return Ok(deduplicate_macro_ids(cli_macro_ids.iter().cloned()));
    }

    let Some(raw_ids) = env_macro_ids else {
        return Err(ConfigError::MissingMacroIds);
    };

    if raw_ids.trim().is_empty() {
        return Err(ConfigError::MissingMacroIds);
    }

    let mut parsed = Vec::new();
    for (index, entry) in raw_ids.split(',').enumerate() {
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

/// Validate `INTERNAL_AUTH_KEY` without ever echoing its value.
pub(crate) fn validate_internal_auth_key(raw: &str) -> Result<InternalAuthKey, TargetRefusal> {
    validate_header_secret(raw)
        .map_err(|reason| TargetRefusal::InvalidInternalAuthKey { reason })?;
    Ok(InternalAuthKey(raw.to_owned()))
}

/// Validate `FUSIONAUTH_API_KEY` without ever echoing its value.
pub(crate) fn validate_fusionauth_api_key(raw: &str) -> Result<FusionauthApiKey, TargetRefusal> {
    validate_header_secret(raw)
        .map_err(|reason| TargetRefusal::InvalidFusionauthApiKey { reason })?;
    Ok(FusionauthApiKey(raw.to_owned()))
}

/// Validate `GMAIL_CLIENT_SECRET` without ever echoing its value.
pub(crate) fn validate_gmail_client_secret(raw: &str) -> Result<GmailClientSecret, TargetRefusal> {
    validate_secret_value(raw)
        .map_err(|reason| TargetRefusal::InvalidGmailClientSecret { reason })?;
    Ok(GmailClientSecret(raw.to_owned()))
}

/// Validate `FUSIONAUTH_IDENTITY_PROVIDER_ID` without ever echoing its value.
pub(crate) fn validate_fusionauth_identity_provider_id(
    raw: &str,
) -> Result<FusionauthIdentityProviderId, TargetRefusal> {
    validate_secret_value(raw)
        .map_err(|reason| TargetRefusal::InvalidFusionauthIdentityProviderId { reason })?;
    Ok(FusionauthIdentityProviderId(raw.to_owned()))
}

/// Validate `GMAIL_CLIENT_ID` without ever echoing its value.
pub(crate) fn validate_gmail_client_id(raw: &str) -> Result<GmailClientId, TargetRefusal> {
    validate_secret_value(raw).map_err(|reason| TargetRefusal::InvalidGmailClientId { reason })?;
    Ok(GmailClientId(raw.to_owned()))
}

fn validate_secret_value(raw: &str) -> Result<(), &'static str> {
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

fn validate_header_secret(raw: &str) -> Result<(), &'static str> {
    validate_secret_value(raw)?;

    if raw.bytes().any(|byte| !(0x20..=0x7E).contains(&byte)) {
        return Err("must be a valid ASCII HTTP header value");
    }

    Ok(())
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
            validate_remote_host(environment, url.host()).map_err(err)?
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

/// Resolve and validate the Document Storage Service URL strictly for the selected environment.
///
/// Any ambient `OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL` is always validated against `--env` so
/// cross-environment overrides fail closed with exit code `3`.
pub(crate) fn resolve_dss_url(
    environment: Environment,
    cli_dss_url: Option<&str>,
    env_dss_url: Option<&str>,
    env_override_dss_url: Option<&str>,
) -> Result<ValidatedDssUrl, TargetRefusal> {
    let validated_override = match env_override_dss_url {
        Some(raw) => Some(validate_dss_url(environment, raw)?),
        None => None,
    };

    if let Some(raw) = cli_dss_url {
        return validate_dss_url(environment, raw);
    }

    match (env_dss_url, validated_override) {
        (Some(raw_dss), Some(override_url)) => {
            let validated_dss = validate_dss_url(environment, raw_dss)?;
            if validated_dss.as_str() != override_url.as_str() {
                return Err(TargetRefusal::InvalidDssUrl {
                    reason: "DSS_URL and OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL conflict",
                });
            }
            Ok(validated_dss)
        }
        (Some(raw_dss), None) => validate_dss_url(environment, raw_dss),
        (None, Some(override_url)) => Ok(override_url),
        (None, None) => {
            let default = DocumentStorageServiceUrl::default_for_environment(environment);
            validate_dss_url(environment, default.as_str())
        }
    }
}

/// Validate a Document Storage Service base URL against the selected environment.
pub(crate) fn validate_dss_url(
    environment: Environment,
    raw: &str,
) -> Result<ValidatedDssUrl, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidDssUrl { reason };

    let url = parse_and_validate_http_service_url(environment, raw, true).map_err(err)?;
    let normalized = url.as_str().trim_end_matches('/').to_owned();

    Ok(ValidatedDssUrl(normalized))
}

/// Resolve and validate the FusionAuth base URL when provided via CLI or environment.
pub(crate) fn resolve_fusionauth_base_url(
    environment: Environment,
    cli_url: Option<&str>,
    env_url: Option<&str>,
) -> Result<Option<ValidatedFusionauthBaseUrl>, TargetRefusal> {
    match cli_url.or(env_url) {
        Some(raw) => validate_fusionauth_base_url(environment, raw).map(Some),
        None => Ok(None),
    }
}

/// Validate a FusionAuth base URL against the selected environment.
pub(crate) fn validate_fusionauth_base_url(
    environment: Environment,
    raw: &str,
) -> Result<ValidatedFusionauthBaseUrl, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidFusionauthBaseUrl { reason };

    let url = parse_and_validate_http_service_url(environment, raw, false).map_err(err)?;
    let normalized = url.as_str().trim_end_matches('/').to_owned();

    Ok(ValidatedFusionauthBaseUrl(normalized))
}

fn parse_and_validate_http_service_url(
    environment: Environment,
    raw: &str,
    check_dss_defaults: bool,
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
            if check_dss_defaults {
                validate_remote_dss_host(environment, url.host())?;
            } else {
                validate_remote_host(environment, url.host())?;
            }
        }
    }

    Ok(url)
}

/// Validate a presigned storage upload URL returned by DSS against the selected environment.
///
/// Unlike base service URLs, presigned URLs carry signed query parameters; userinfo, fragments,
/// port `0`, wrong-scheme URLs, link-local/loopback addresses on remote envs, remote hosts on
/// `local`, and cross-environment hosts are all refused without ever echoing the URL.
pub(crate) fn validate_presigned_upload_url(
    environment: Environment,
    raw: &str,
) -> Result<Url, &'static str> {
    validate_raw_url_bytes(raw)?;

    let url = Url::parse(raw).map_err(|_| "is not a valid URL")?;
    if url.cannot_be_a_base()
        || !url.username().is_empty()
        || url.password().is_some()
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
            validate_remote_host(environment, url.host())?;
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

fn is_local_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_unspecified() || ip.is_link_local() || ip.octets()[0] == 0
}

/// Validate a remote host, refusing loopback, unspecified, `*.localhost`,
/// IPv4-mapped/compatible local IPv6, and shorthand/non-canonical IPv4 forms.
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
            let segments = ip.segments();
            let compat_local = segments[..6] == [0, 0, 0, 0, 0, 0] && {
                let v4 = Ipv4Addr::from(((u32::from(segments[6])) << 16) | u32::from(segments[7]));
                is_local_ipv4(v4)
            };
            let is_link_local = (segments[0] & 0xffc0) == 0xfe80;
            if ip.is_loopback()
                || ip.is_unspecified()
                || is_link_local
                || mapped_local
                || compat_local
            {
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
            if normalized.is_empty() || is_local_domain(normalized) {
                return Err("must not target a local or loopback host");
            }

            // Catch canonical and shorthand/octal/hex IPv4 literals that WHATWG leaves
            // as `Host::Domain` on non-special schemes like `postgres://`.
            if let Some(ipv4_check) = inspect_numeric_host(normalized) {
                match ipv4_check {
                    NumericHost::Canonical(ip) => {
                        if is_local_ipv4(ip) {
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
        || (last.bytes().all(|byte| byte.is_ascii_digit()) && !last.is_empty())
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

fn default_dss_host(url_str: &str) -> Option<&str> {
    url_str
        .strip_prefix("https://")
        .or_else(|| url_str.strip_prefix("http://"))
        .map(|rest| rest.split(['/', ':']).next().unwrap_or_default())
}

fn validate_remote_host(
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

fn validate_remote_dss_host(
    environment: Environment,
    host: Option<Host<&str>>,
) -> Result<String, &'static str> {
    let resolved = validate_remote_host(environment, host)?;
    let normalized = resolved.trim_end_matches('.');

    match environment {
        Environment::Develop => {
            let is_prod_default = default_dss_host(DocumentStorageServiceUrl::PROD)
                .is_some_and(|prod_host| normalized.eq_ignore_ascii_case(prod_host));
            if is_prod_default {
                return Err(
                    "host appears to target another environment while --env dev was selected",
                );
            }
        }
        Environment::Production => {
            let is_dev_default = default_dss_host(DocumentStorageServiceUrl::DEV)
                .is_some_and(|dev_host| normalized.eq_ignore_ascii_case(dev_host));
            if is_dev_default {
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
