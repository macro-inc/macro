use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt;
use std::net::Ipv4Addr;
use std::num::NonZeroUsize;
use std::str::FromStr;
use std::time::Duration;

use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use thiserror::Error;
use url::{Host, Url};

const DEFAULT_POSTGRES_PORT: u16 = 5432;

/// Default concurrent users processed when neither `--concurrency` nor `CONCURRENCY` is set.
pub(crate) const DEFAULT_CONCURRENCY: usize = 1;

/// Maximum concurrent users allowed to bound PostgreSQL connection usage.
pub(crate) const MAX_CONCURRENCY: usize = 50;

/// Default starting heap block when neither `--start-block` nor `START_BLOCK` is set.
pub(crate) const DEFAULT_START_BLOCK: i64 = 0;

/// Default heap blocks read per batch when neither `--blocks-per-batch` nor `BLOCKS_PER_BATCH` is set.
pub(crate) const DEFAULT_BLOCKS_PER_BATCH: usize = 50;

/// Maximum heap blocks per batch to keep per-transaction work bounded.
pub(crate) const MAX_BLOCKS_PER_BATCH: usize = 2_000;

/// Default pause between batches in milliseconds when neither `--pause-ms` nor `PAUSE_MS` is set.
pub(crate) const DEFAULT_PAUSE_MS: u64 = 200;

/// What the attachment flag backfill pass does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackfillMode {
    /// Read-only scan: count unflagged threads without writing (default).
    DryRun,
    /// Set `email_threads.has_pdf_attachment`, `has_image_attachment`, and
    /// `has_document_attachment` in PostgreSQL (`--execute`).
    Execute,
}

impl BackfillMode {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::DryRun => "dry-run",
            Self::Execute => "execute",
        }
    }
}

/// Bounded user concurrency (`1..=50`, default `1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Concurrency(NonZeroUsize);

impl Concurrency {
    pub(crate) const DEFAULT: Self =
        Self(NonZeroUsize::MIN.saturating_add(DEFAULT_CONCURRENCY - 1));

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }
}

impl Default for Concurrency {
    fn default() -> Self {
        Self::DEFAULT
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

/// Bounded heap-block batch size (`1..=2000`, default `50`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlocksPerBatch(NonZeroUsize);

impl BlocksPerBatch {
    pub(crate) const DEFAULT: Self =
        Self(NonZeroUsize::MIN.saturating_add(DEFAULT_BLOCKS_PER_BATCH - 1));

    pub(crate) const fn get(self) -> usize {
        self.0.get()
    }

    pub(crate) fn as_i64(self) -> i64 {
        i64::try_from(self.0.get()).unwrap_or(i64::MAX)
    }
}

impl Default for BlocksPerBatch {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl fmt::Display for BlocksPerBatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Argument parsing error for `--blocks-per-batch`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum BlocksPerBatchParseError {
    #[error("blocks-per-batch must be an integer between 1 and {MAX_BLOCKS_PER_BATCH}")]
    Invalid,
}

/// Parse a bounded batch size in `1..=2000`.
pub(crate) fn parse_blocks_per_batch(
    raw: &str,
) -> Result<BlocksPerBatch, BlocksPerBatchParseError> {
    let trimmed = raw.trim();
    let parsed = trimmed
        .parse::<usize>()
        .map_err(|_| BlocksPerBatchParseError::Invalid)?;

    if parsed == 0 || parsed > MAX_BLOCKS_PER_BATCH {
        return Err(BlocksPerBatchParseError::Invalid);
    }

    let non_zero = NonZeroUsize::new(parsed).ok_or(BlocksPerBatchParseError::Invalid)?;
    Ok(BlocksPerBatch(non_zero))
}

/// Non-negative PostgreSQL heap block number (`0..=i64::MAX`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BlockNumber(i64);

impl BlockNumber {
    pub(crate) const ZERO: Self = Self(DEFAULT_START_BLOCK);

    pub(crate) fn try_from_i64(value: i64) -> Result<Self, BlockNumberParseError> {
        if value < 0 {
            return Err(BlockNumberParseError::Invalid);
        }

        Ok(Self(value))
    }

    pub(crate) const fn get(self) -> i64 {
        self.0
    }

    /// Advance by one batch without overflowing `i64`.
    pub(crate) fn saturating_add_batch(self, batch: BlocksPerBatch) -> Self {
        Self(self.0.saturating_add(batch.as_i64()))
    }

    /// Compute the midpoint of `self..end` without overflowing `i64`.
    pub(crate) fn midpoint(self, end: Self) -> Self {
        Self(self.0 + (end.0 - self.0) / 2)
    }
}

impl fmt::Display for BlockNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Argument parsing error for `--start-block` and `--end-block`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum BlockNumberParseError {
    #[error("block number must be a non-negative integer fitting in a signed 64-bit integer")]
    Invalid,
}

/// Parse a non-negative block number fitting in `0..=i64::MAX`.
pub(crate) fn parse_block_number(raw: &str) -> Result<BlockNumber, BlockNumberParseError> {
    let trimmed = raw.trim();
    let parsed_u64 = trimmed
        .parse::<u64>()
        .map_err(|_| BlockNumberParseError::Invalid)?;
    let parsed_i64 = i64::try_from(parsed_u64).map_err(|_| BlockNumberParseError::Invalid)?;
    BlockNumber::try_from_i64(parsed_i64)
}

/// Validated parameters for a heap-block table pass over `email_attachments`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlockPassConfig {
    pub(crate) start_block: BlockNumber,
    pub(crate) end_block: Option<BlockNumber>,
    pub(crate) blocks_per_batch: BlocksPerBatch,
    pub(crate) pause: Duration,
}

/// Validated pass scope for an attachment flag backfill run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BackfillScope {
    Users(Vec<MacroUserIdStr<'static>>),
    Blocks(BlockPassConfig),
}

impl BackfillScope {
    /// Credential- and PII-free scope label safe for confirmation prompts and stderr.
    pub(crate) fn confirmation_scope(&self) -> String {
        match self {
            Self::Users(ids) if ids.len() == 1 => "1 macro ID".to_owned(),
            Self::Users(ids) => format!("{} macro IDs", ids.len()),
            Self::Blocks(cfg) => {
                let end = cfg
                    .end_block
                    .map_or_else(|| "table-end".to_owned(), |block| block.to_string());
                format!("heap-block pass [{}..{end}]", cfg.start_block)
            }
        }
    }

    /// Credential- and PII-free runtime knobs summary safe for confirmation prompts and stderr.
    pub(crate) fn confirmation_knobs(&self, concurrency: Concurrency) -> String {
        match self {
            Self::Users(_) => format!("concurrency {concurrency}"),
            Self::Blocks(cfg) => format!(
                "blocks-per-batch {}, pause {}ms, concurrency {concurrency}",
                cfg.blocks_per_batch,
                cfg.pause.as_millis()
            ),
        }
    }
}

/// CLI-supplied scope arguments forwarded into scope resolution.
pub(crate) struct CliScopeInputs<'a> {
    pub(crate) macro_ids: &'a [MacroUserIdStr<'static>],
    pub(crate) all_blocks: bool,
    pub(crate) start_block: Option<BlockNumber>,
    pub(crate) end_block: Option<BlockNumber>,
    pub(crate) blocks_per_batch: Option<BlocksPerBatch>,
    pub(crate) pause_ms: Option<u64>,
}

/// Environment fallback values forwarded into scope resolution.
pub(crate) struct EnvScopeInputs<'a> {
    pub(crate) macro_ids: Option<&'a str>,
    pub(crate) start_block: Option<&'a str>,
    pub(crate) end_block: Option<&'a str>,
    pub(crate) blocks_per_batch: Option<&'a str>,
    pub(crate) pause_ms: Option<&'a str>,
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
    #[error("confirmation was not received; no attachment flags were updated")]
    ConfirmationDeclined,
    #[error("unset {name:?} before running backfill_attachment_flags")]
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
        "nothing to backfill: pass --macro-id <MACRO_USER_ID> (or MACRO_IDS) or --all-blocks with --execute; omit --execute for a dry run"
    )]
    ExecuteRequiresScope,
    #[error(
        "--end-block / END_BLOCK bounds the heap-block pass; unset MACRO_IDS or pass --all-blocks instead of --macro-id"
    )]
    EndBlockWithMacroIds,
    #[error("--end-block ({end_block}) must be greater than --start-block ({start_block})")]
    InvalidBlockRange { start_block: i64, end_block: i64 },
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
    #[error("START_BLOCK must be a non-negative integer fitting in a signed 64-bit integer")]
    InvalidStartBlockEnv,
    #[error("END_BLOCK must be a non-negative integer fitting in a signed 64-bit integer")]
    InvalidEndBlockEnv,
    #[error("BLOCKS_PER_BATCH must be an integer between 1 and {MAX_BLOCKS_PER_BATCH}")]
    InvalidBlocksPerBatchEnv,
    #[error("PAUSE_MS must be a non-negative integer")]
    InvalidPauseMsEnv,
}

/// Distinguishes safety/scope refusals (exit 3) from malformed env configuration (exit 1).
#[derive(Debug)]
pub(crate) enum ScopeError {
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

/// Resolve the backfill pass scope and validate block range parameters.
///
/// CLI `--macro-id` / `--all-blocks` override the `MACRO_IDS` environment fallback.
/// A write run (`--execute`) requires explicit `--macro-id` (or `MACRO_IDS`) or `--all-blocks`;
/// a dry run without `--macro-id`/`MACRO_IDS` defaults to the read-only heap-block scan.
pub(crate) fn resolve_backfill_scope(
    cli: &CliScopeInputs<'_>,
    env: &EnvScopeInputs<'_>,
    mode: BackfillMode,
) -> Result<BackfillScope, ScopeError> {
    if !cli.macro_ids.is_empty() {
        if cli.end_block.is_some() || env.end_block.is_some() {
            return Err(ScopeError::Refusal(TargetRefusal::EndBlockWithMacroIds));
        }

        return Ok(BackfillScope::Users(deduplicate_macro_ids(
            cli.macro_ids.iter().cloned(),
        )));
    }

    if !cli.all_blocks
        && let Some(raw_ids) = env.macro_ids
    {
        if cli.end_block.is_some() || env.end_block.is_some() {
            return Err(ScopeError::Refusal(TargetRefusal::EndBlockWithMacroIds));
        }

        let parsed = parse_env_macro_ids(raw_ids).map_err(ScopeError::Config)?;
        return Ok(BackfillScope::Users(parsed));
    }

    if mode == BackfillMode::Execute && !cli.all_blocks {
        return Err(ScopeError::Refusal(TargetRefusal::ExecuteRequiresScope));
    }

    let start_block =
        resolve_start_block(cli.start_block, env.start_block).map_err(ScopeError::Config)?;
    let end_block = resolve_end_block(cli.end_block, env.end_block).map_err(ScopeError::Config)?;
    if let Some(end) = end_block
        && end <= start_block
    {
        return Err(ScopeError::Refusal(TargetRefusal::InvalidBlockRange {
            start_block: start_block.get(),
            end_block: end.get(),
        }));
    }

    let blocks_per_batch = resolve_blocks_per_batch(cli.blocks_per_batch, env.blocks_per_batch)
        .map_err(ScopeError::Config)?;
    let pause = resolve_pause(cli.pause_ms, env.pause_ms).map_err(ScopeError::Config)?;

    Ok(BackfillScope::Blocks(BlockPassConfig {
        start_block,
        end_block,
        blocks_per_batch,
        pause,
    }))
}

fn resolve_start_block(
    cli_start_block: Option<BlockNumber>,
    env_start_block: Option<&str>,
) -> Result<BlockNumber, ConfigError> {
    if let Some(block) = cli_start_block {
        return Ok(block);
    }

    let Some(raw) = env_start_block else {
        return Ok(BlockNumber::ZERO);
    };

    parse_block_number(raw).map_err(|_| ConfigError::InvalidStartBlockEnv)
}

fn resolve_end_block(
    cli_end_block: Option<BlockNumber>,
    env_end_block: Option<&str>,
) -> Result<Option<BlockNumber>, ConfigError> {
    if let Some(block) = cli_end_block {
        return Ok(Some(block));
    }

    let Some(raw) = env_end_block else {
        return Ok(None);
    };

    parse_block_number(raw)
        .map(Some)
        .map_err(|_| ConfigError::InvalidEndBlockEnv)
}

fn resolve_blocks_per_batch(
    cli_blocks_per_batch: Option<BlocksPerBatch>,
    env_blocks_per_batch: Option<&str>,
) -> Result<BlocksPerBatch, ConfigError> {
    if let Some(batch) = cli_blocks_per_batch {
        return Ok(batch);
    }

    let Some(raw) = env_blocks_per_batch else {
        return Ok(BlocksPerBatch::default());
    };

    parse_blocks_per_batch(raw).map_err(|_| ConfigError::InvalidBlocksPerBatchEnv)
}

fn resolve_pause(
    cli_pause_ms: Option<u64>,
    env_pause_ms: Option<&str>,
) -> Result<Duration, ConfigError> {
    if let Some(ms) = cli_pause_ms {
        return Ok(Duration::from_millis(ms));
    }

    let Some(raw) = env_pause_ms else {
        return Ok(Duration::from_millis(DEFAULT_PAUSE_MS));
    };

    let ms = raw
        .trim()
        .parse::<u64>()
        .map_err(|_| ConfigError::InvalidPauseMsEnv)?;
    Ok(Duration::from_millis(ms))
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
