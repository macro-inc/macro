use anyhow::Context;
use calendar_events_core::models::GoogleWatchConfig;
use macro_auth::InternalApiKey;
pub use macro_env::Environment;
use macro_env_var::env_vars;
use secretsmanager_client::LocalOrRemoteSecret;

#[cfg(test)]
mod test;

/// Push notification channels are opened only when both optional watch
/// variables are configured; without them the periodic poll is the sole
/// freshness mechanism.
pub fn calendar_watch_config() -> Option<GoogleWatchConfig> {
    // A variable set to an empty string must count as unset: a blank token
    // would verify blank-header webhook requests.
    let read = |name| {
        macro_env_var::maybe_read_env(name)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let address = read("CALENDAR_WATCH_WEBHOOK_URL")?;
    let token = read("CALENDAR_WATCH_TOKEN")?;
    Some(GoogleWatchConfig { address, token })
}

env_vars! {
    pub struct KafkaBrokers;
    pub struct MacroDbUrl;
    pub struct RedisUri;
    pub struct AuthenticationServiceSecretKey;
}

#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// Outlook sync can be paused without stopping Google Calendar.
    #[macro_config_default(false)]
    pub outlook_sync_enabled: bool,
    /// Reject new Outlook calendar writes while preserving reads and local disconnect.
    #[macro_config_default(false)]
    pub outlook_writes_enabled: bool,

    /// The connection URL for the macrodb instance this application should use.
    /// For deployed applications, this is a secret stored in AWS Secrets Manager.
    pub macro_db_url: MacroDbUrl,

    /// The port to listen for HTTP requests on.
    #[macro_config_default(8080)]
    pub port: usize,

    /// The Redis URI for the Redis this application should use.
    pub redis_uri: RedisUri,

    /// Comma-separated Kafka bootstrap servers for the macro event broker.
    pub kafka_brokers: KafkaBrokers,

    /// The environment we are in
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,

    /// Serve the internal RPC API from a local process. The generated local
    /// stack enables it and supplies the leaf; plain local runs stay HTTP-only.
    /// Deployed environments always serve it.
    #[macro_config_default(false)]
    pub local_internal_rpc_enabled: bool,

    /// Master switch for calendar sync. When `false` (the default) the sync
    /// scheduler stays parked, the calendar outbox stops publishing, and
    /// calendar backfill deliveries requeue their outbox rows. Enabling it
    /// later resumes everything without a migration.
    #[macro_config_default(false)]
    pub calendar_sync_enabled: bool,

    /// Enable read-only calendar projections shared with current teammates.
    #[macro_config_default(false)]
    pub calendar_team_sharing_enabled: bool,

    /// Auth service secret key, used for internal access
    pub authentication_service_secret_key: LocalOrRemoteSecret<AuthenticationServiceSecretKey>,

    /// The internal api key
    pub internal_api_key: InternalApiKey,

    /// The number of workers we spawn for the calendar backfill queue
    #[macro_config_default(25)]
    pub backfill_queue_workers: i32,

    /// The queue max messages per poll for the calendar backfill queue
    #[macro_config_default(1)]
    pub backfill_queue_max_messages: i32,

    /// The queue max messages per poll
    #[macro_config_default(10)]
    pub queue_max_messages: i32,

    /// The queue wait time seconds
    #[macro_config_default(20)]
    pub queue_wait_time_seconds: i32,

    /// The size of the sliding window we use for Google Calendar rate limiting.
    #[macro_config_default(60)]
    pub redis_rate_limit_window_secs: u32,
}

/// A local HTTP-only process may omit all RPC credentials. Reject partial or
/// unreadable inputs without including their contents in the error.
pub fn should_serve_internal_rpc(
    environment: Environment,
    local_enabled: bool,
    mut read_credential: impl FnMut(&'static str) -> Result<Option<String>, std::env::VarError>,
) -> anyhow::Result<bool> {
    if !matches!(environment, Environment::Local) || local_enabled {
        return Ok(true);
    }

    for key in [
        "INTERNAL_RPC_CERTIFICATE",
        "INTERNAL_RPC_PRIVATE_KEY",
        "INTERNAL_RPC_CA_BUNDLE",
    ] {
        if !matches!(read_credential(key), Ok(None)) {
            anyhow::bail!(
                "{key} is set while local calendar service RPC is disabled. Set LOCAL_INTERNAL_RPC_ENABLED=true with all RPC credentials, or remove the RPC credentials."
            );
        }
    }

    Ok(false)
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        macro_config::ConfigLoader::load::<Config>().context("failed to load config")
    }

    /// The Outlook background loops this task runs.
    pub fn outlook_loops(&self) -> OutlookLoops {
        OutlookLoops::new(
            self.calendar_sync_enabled,
            self.outlook_sync_enabled,
            self.outlook_writes_enabled,
        )
    }
}

/// The Outlook background loops a calendar task runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutlookLoops {
    /// Discovery and delta sync against Microsoft Graph.
    pub sync: bool,
    /// The projection relay, the only path an Outlook event's changes take to
    /// the calendar topic and to its viewers, whether a sync or a Macro write
    /// made them.
    pub relay: bool,
}

impl OutlookLoops {
    /// The calendar sync switch, which also mounts the mutation routes, gates
    /// both. Within it the relay runs whenever an Outlook event can change: a
    /// write queues an outbox row even while sync is paused.
    pub fn new(calendar_sync: bool, outlook_sync: bool, outlook_writes: bool) -> Self {
        Self {
            sync: calendar_sync && outlook_sync,
            relay: calendar_sync && (outlook_sync || outlook_writes),
        }
    }
}
