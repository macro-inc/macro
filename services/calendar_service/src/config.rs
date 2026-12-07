use anyhow::Context;
use calendar_events_core::models::GoogleWatchConfig;
use macro_auth::InternalApiKey;
pub use macro_env::Environment;
use macro_env_var::env_vars;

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
    /// This service's internal-RPC certificate (PEM); its spiffe SAN names
    /// the service to the services it calls.
    pub struct InternalRpcCertificate;
    /// The private key (PEM) of [`InternalRpcCertificate`].
    pub struct InternalRpcPrivateKey;
    /// What the services this one calls over internal RPC are trusted by (PEM).
    pub struct InternalRpcCaBundle;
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

    /// Master switch for calendar sync. When `false` (the default) the sync
    /// scheduler stays parked, the calendar outbox stops publishing, and
    /// calendar backfill deliveries requeue their outbox rows. Enabling it
    /// later resumes everything without a migration.
    #[macro_config_default(false)]
    pub calendar_sync_enabled: bool,

    /// Enable read-only calendar projections shared with current teammates.
    #[macro_config_default(false)]
    pub calendar_team_sharing_enabled: bool,

    /// Internal-RPC certificate (see [`InternalRpcCertificate`]).
    pub internal_rpc_certificate: InternalRpcCertificate,

    /// Internal-RPC private key (see [`InternalRpcPrivateKey`]).
    pub internal_rpc_private_key: InternalRpcPrivateKey,

    /// Internal-RPC trust (see [`InternalRpcCaBundle`]).
    pub internal_rpc_ca_bundle: InternalRpcCaBundle,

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

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        macro_config::ConfigLoader::load::<Config>().context("failed to load config")
    }

    /// This service's identity and trust for internal RPC calls.
    pub fn internal_rpc_credentials(
        &self,
    ) -> authentication_service_rpc::client::InternalRpcCredentials {
        authentication_service_rpc::client::InternalRpcCredentials {
            certificate_pem: self.internal_rpc_certificate.as_ref().to_owned(),
            private_key_pem: self.internal_rpc_private_key.as_ref().to_owned().into(),
            ca_bundle_pem: self.internal_rpc_ca_bundle.as_ref().to_owned(),
        }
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
