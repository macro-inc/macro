use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt;
use std::net::Ipv4Addr;
use std::str::FromStr;

use macro_env::Environment;
use macro_queues::ContactsQueue;
use macro_user_id::user_id::MacroUserIdStr;
use thiserror::Error;
use url::{Host, Url};

use super::Mode;

const DEFAULT_POSTGRES_PORT: u16 = 5432;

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

/// Validated contacts SQS queue name or URL bound to the selected environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValidatedContactsQueue {
    value: String,
    local_origin: Option<String>,
}

impl ValidatedContactsQueue {
    fn from_default(queue: ContactsQueue) -> Self {
        Self {
            value: queue.as_str().to_owned(),
            local_origin: None,
        }
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.value
    }

    pub(crate) fn local_origin(&self) -> Option<&str> {
        self.local_origin.as_deref()
    }
}

/// Validated local AWS endpoint URL used only when `--env local` is selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValidatedLocalAwsEndpoint {
    url: String,
}

impl ValidatedLocalAwsEndpoint {
    pub(crate) fn as_str(&self) -> &str {
        &self.url
    }
}

/// Validated PostHog feature-flag configuration with redacted `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ValidatedPosthogConfig {
    api_key: Option<String>,
    host: Option<String>,
}

impl ValidatedPosthogConfig {
    pub(crate) fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }

    pub(crate) fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }
}

impl fmt::Debug for ValidatedPosthogConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValidatedPosthogConfig")
            .field("has_api_key", &self.api_key.is_some())
            .field("host", &self.host)
            .finish()
    }
}

/// Fail-closed refusal reasons that exit with status `3` before connecting or writing.
///
/// Messages must never echo raw URLs, credentials, PostHog keys, or email addresses.
#[derive(Debug, Error)]
pub(crate) enum TargetRefusal {
    #[error("--execute requires an interactive terminal for confirmation, or pass --yes")]
    NonTtyExecuteRequiresYes,
    #[error("confirmation was not received; no contacts were published")]
    ConfirmationDeclined,
    #[error("unset {name:?} before running backfill_contacts")]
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
    #[error("contacts queue {reason}")]
    InvalidContactsQueue { reason: &'static str },
    #[error("local AWS endpoint {reason}")]
    InvalidLocalAwsEndpoint { reason: &'static str },
    #[error("PostHog configuration {reason}")]
    InvalidPosthogConfig { reason: &'static str },
}

/// Configuration errors that fail operationally with status `1` before connecting.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum ConfigError {
    #[error("DATABASE_URL is not set")]
    MissingDatabaseUrl,
    #[error("no macro IDs provided; pass --macro-id <MACRO_USER_ID> or set MACRO_IDS")]
    EmptyMacroIds,
    #[error("MACRO_IDS contains an invalid macro user ID at entry {position}")]
    InvalidMacroIdInEnv { position: usize },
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

/// Refuse ambient `PG*`, `LOG_SENSITIVE_BODIES`, and remote AWS endpoint overrides.
pub(crate) fn validate_process_overrides(
    environment: Environment,
    keys: impl IntoIterator<Item = OsString>,
) -> Result<(), TargetRefusal> {
    for key in keys {
        let name = key.to_string_lossy();
        let is_pg = name.starts_with("PG");
        let is_sensitive_logging = name.as_ref() == "LOG_SENSITIVE_BODIES";
        let is_remote_aws_override =
            matches!(environment, Environment::Develop | Environment::Production)
                && (name.starts_with("AWS_ENDPOINT_URL") || name.as_ref() == "LOCAL_AWS_URL");

        if is_pg || is_sensitive_logging || is_remote_aws_override {
            return Err(TargetRefusal::AmbientOverride {
                name: name.into_owned(),
            });
        }
    }

    Ok(())
}

/// Resolve and deduplicate macro IDs from CLI flags or `MACRO_IDS` env fallback.
pub(crate) fn resolve_macro_ids(
    cli_ids: &[MacroUserIdStr<'static>],
    env_macro_ids: Option<&str>,
) -> Result<Vec<MacroUserIdStr<'static>>, ConfigError> {
    if !cli_ids.is_empty() {
        return Ok(deduplicate_macro_ids(cli_ids.iter().cloned()));
    }

    let Some(raw) = env_macro_ids else {
        return Err(ConfigError::EmptyMacroIds);
    };

    if raw.trim().is_empty() {
        return Err(ConfigError::EmptyMacroIds);
    }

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

fn deduplicate_macro_ids(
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

/// Resolve and validate the contacts SQS queue strictly for the selected environment.
pub(crate) fn resolve_contacts_queue(
    environment: Environment,
    cli_queue: Option<&str>,
    env_contacts_queue: Option<&str>,
    env_override_contacts_queue: Option<&str>,
) -> Result<ValidatedContactsQueue, TargetRefusal> {
    if let Some(raw) = cli_queue {
        return validate_contacts_queue(environment, raw);
    }

    match (env_contacts_queue, env_override_contacts_queue) {
        (Some(contacts_queue), Some(override_queue)) => {
            let validated_contacts = validate_contacts_queue(environment, contacts_queue)?;
            let validated_override = validate_contacts_queue(environment, override_queue)?;
            if validated_contacts.as_str() != validated_override.as_str() {
                return Err(TargetRefusal::InvalidContactsQueue {
                    reason: "CONTACTS_QUEUE and OVERRIDE_CONTACTS_QUEUE conflict",
                });
            }
            Ok(validated_contacts)
        }
        (Some(raw), None) | (None, Some(raw)) => validate_contacts_queue(environment, raw),
        (None, None) => Ok(ValidatedContactsQueue::from_default(
            ContactsQueue::default_for_environment(environment),
        )),
    }
}

/// Validate a contacts queue name or URL against the selected environment.
pub(crate) fn validate_contacts_queue(
    environment: Environment,
    raw: &str,
) -> Result<ValidatedContactsQueue, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidContactsQueue { reason };

    validate_raw_url_bytes(raw).map_err(err)?;

    if raw.contains("://") {
        return validate_contacts_queue_url(environment, raw).map_err(err);
    }

    validate_bare_queue_name(raw).map_err(err)?;
    validate_queue_name_for_env(environment, raw).map_err(err)?;

    Ok(ValidatedContactsQueue {
        value: raw.to_owned(),
        local_origin: None,
    })
}

fn validate_contacts_queue_url(
    environment: Environment,
    raw: &str,
) -> Result<ValidatedContactsQueue, &'static str> {
    let url = Url::parse(raw).map_err(|_| "is not a valid URL")?;
    if url.cannot_be_a_base()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("URL has unsupported fields");
    }

    let queue_name = url
        .path_segments()
        .and_then(|mut segments| segments.rfind(|segment| !segment.is_empty()))
        .ok_or("URL must include a queue name in its path")?;
    validate_bare_queue_name(queue_name)?;

    match environment {
        Environment::Local => {
            if !matches!(url.scheme(), "http" | "https") {
                return Err("local URL must use http:// or https://");
            }
            let host = validate_loopback_host(url.host())?;
            if has_env_token(queue_name, "dev")
                || has_env_token(queue_name, "prod")
                || has_env_token(queue_name, "prd")
            {
                return Err("URL queue name targets a non-local environment");
            }

            let formatted_host = if host.contains(':') {
                format!("[{host}]")
            } else {
                host
            };
            let local_origin = match url.port() {
                Some(port) => format!("{}://{formatted_host}:{port}", url.scheme()),
                None => format!("{}://{formatted_host}", url.scheme()),
            };

            Ok(ValidatedContactsQueue {
                value: url.as_str().to_owned(),
                local_origin: Some(local_origin),
            })
        }
        Environment::Develop | Environment::Production => {
            if url.scheme() != "https" {
                return Err("remote URL must use https://");
            }
            validate_non_loopback_host(url.host())?;
            validate_queue_name_for_env(environment, queue_name)?;

            Ok(ValidatedContactsQueue {
                value: url.as_str().to_owned(),
                local_origin: None,
            })
        }
    }
}

fn validate_bare_queue_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err("contains invalid queue name characters");
    }

    Ok(())
}

fn validate_queue_name_for_env(environment: Environment, name: &str) -> Result<(), &'static str> {
    match environment {
        Environment::Local => {
            if name != ContactsQueue::LOCAL {
                return Err(
                    "does not match --env local (expected \"contacts-queue\" or a loopback URL)",
                );
            }
        }
        Environment::Develop => {
            if name == ContactsQueue::LOCAL
                || has_env_token(name, "local")
                || has_env_token(name, "prod")
                || has_env_token(name, "prd")
                || !has_env_token(name, "dev")
            {
                return Err("does not match --env dev");
            }
        }
        Environment::Production => {
            if name == ContactsQueue::LOCAL
                || has_env_token(name, "local")
                || has_env_token(name, "dev")
                || !(has_env_token(name, "prod") || has_env_token(name, "prd"))
            {
                return Err("does not match --env prod");
            }
        }
    }

    Ok(())
}

fn has_env_token(name: &str, token: &str) -> bool {
    let base = name
        .strip_suffix(".fifo")
        .or_else(|| name.strip_suffix(".FIFO"))
        .unwrap_or(name);
    base.split(['-', '_'])
        .any(|segment| segment.eq_ignore_ascii_case(token))
}

/// Resolve and validate the local AWS SQS endpoint when `--env local` is selected.
pub(crate) fn resolve_local_aws_endpoint(
    environment: Environment,
    mode: Mode,
    contacts_queue: &ValidatedContactsQueue,
    local_aws_url: Option<&str>,
    aws_endpoint_url: Option<&str>,
    aws_endpoint_url_sqs: Option<&str>,
) -> Result<Option<ValidatedLocalAwsEndpoint>, TargetRefusal> {
    if !matches!(environment, Environment::Local) {
        return Ok(None);
    }

    let mut resolved: Option<String> = None;
    for raw in [local_aws_url, aws_endpoint_url, aws_endpoint_url_sqs]
        .into_iter()
        .flatten()
    {
        let normalized = validate_local_aws_endpoint(raw)?;
        if let Some(existing) = &resolved {
            if existing != &normalized {
                return Err(TargetRefusal::InvalidLocalAwsEndpoint {
                    reason: "variables conflict",
                });
            }
        } else {
            resolved = Some(normalized);
        }
    }

    if let Some(url) = resolved {
        return Ok(Some(ValidatedLocalAwsEndpoint { url }));
    }

    if mode == Mode::Execute {
        if let Some(origin) = contacts_queue.local_origin() {
            return Ok(Some(ValidatedLocalAwsEndpoint {
                url: origin.to_owned(),
            }));
        }

        return Err(TargetRefusal::InvalidLocalAwsEndpoint {
            reason: "requires LOCAL_AWS_URL, AWS_ENDPOINT_URL, AWS_ENDPOINT_URL_SQS, or a loopback CONTACTS_QUEUE URL for --env local --execute",
        });
    }

    Ok(None)
}

fn validate_local_aws_endpoint(raw: &str) -> Result<String, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidLocalAwsEndpoint { reason };

    validate_raw_url_bytes(raw).map_err(err)?;
    let url = Url::parse(raw).map_err(|_| err("is not a valid URL"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.cannot_be_a_base()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(err("has unsupported URL fields"));
    }

    let is_local_host = match url.host() {
        Some(Host::Domain(domain)) => {
            if domain.eq_ignore_ascii_case("localhost") || domain.eq_ignore_ascii_case("localstack")
            {
                true
            } else {
                domain.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
            }
        }
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };

    if !is_local_host {
        return Err(err("must target localhost, loopback, or localstack"));
    }

    Ok(url.as_str().trim_end_matches('/').to_owned())
}

/// Validate optional PostHog API key and host without ever echoing secrets.
pub(crate) fn validate_posthog_config(
    environment: Environment,
    api_key: Option<&str>,
    host: Option<&str>,
) -> Result<ValidatedPosthogConfig, TargetRefusal> {
    let err = |reason: &'static str| TargetRefusal::InvalidPosthogConfig { reason };

    let validated_key = match api_key {
        Some(raw_key) => {
            if raw_key
                .bytes()
                .any(|byte| byte == 0 || byte.is_ascii_control())
            {
                return Err(err("API key must not contain NUL or control characters"));
            }
            let trimmed = raw_key.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
        None => None,
    };

    let validated_host = match host {
        Some(raw_host) => {
            validate_raw_url_bytes(raw_host).map_err(err)?;
            let url = Url::parse(raw_host).map_err(|_| err("host is not a valid URL"))?;
            if url.cannot_be_a_base()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err(err("host has unsupported URL fields"));
            }

            match environment {
                Environment::Local => {
                    if !matches!(url.scheme(), "http" | "https") {
                        return Err(err("host must use http:// or https://"));
                    }
                    if url.scheme() == "http" {
                        validate_loopback_host(url.host()).map_err(err)?;
                    }
                }
                Environment::Develop | Environment::Production => {
                    if url.scheme() != "https" {
                        return Err(err("host must use https:// for remote environments"));
                    }
                    validate_non_loopback_host(url.host()).map_err(err)?;
                }
            }

            Some(url.as_str().trim_end_matches('/').to_owned())
        }
        None => None,
    };

    Ok(ValidatedPosthogConfig {
        api_key: validated_key,
        host: validated_host,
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
            {
                return Err("must target a single remote host");
            }

            let normalized = domain.trim_end_matches('.');
            if normalized.is_empty()
                || normalized.eq_ignore_ascii_case("localhost")
                || normalized.eq_ignore_ascii_case("localhost.localdomain")
                || normalized.eq_ignore_ascii_case("localstack")
            {
                return Err("must not target a local or loopback host");
            }

            if let Ok(ip) = normalized.parse::<Ipv4Addr>() {
                if ip.is_loopback() || ip.is_unspecified() {
                    return Err("must not target loopback or unspecified addresses");
                }
                return Ok(ip.to_string());
            }

            Ok(domain.to_owned())
        }
    }
}

fn validate_remote_postgres_host(
    environment: Environment,
    host: Option<Host<&str>>,
) -> Result<String, &'static str> {
    let resolved = validate_non_loopback_host(host)?;

    let first_label = resolved.split('.').next().unwrap_or_default();
    match environment {
        Environment::Develop => {
            if has_env_token(first_label, "prod") || has_env_token(first_label, "prd") {
                return Err("host appears to target production while --env dev was selected");
            }
        }
        Environment::Production => {
            if has_env_token(first_label, "dev") {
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
