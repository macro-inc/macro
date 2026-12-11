use anyhow::Context;
use datastore_env_vars::{DatabaseUrl, RedisUri};
use macro_auth::InternalApiKey;
pub use macro_env::Environment;
use macro_env_var::{env_vars, maybe_env_vars};

env_vars! {
    pub struct BaseUrl;
    /// PostHog project key for the per-viewer `contacts-list-reads` flag.
    pub struct PosthogApiKey;
}

maybe_env_vars! {
    pub struct ContactsQueueMaxMessages;
    pub struct ContactsQueueWaitTimeSeconds;
}

#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// port number of service
    #[macro_config_default(8080)]
    pub port: usize,
    /// The environment we are in
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// The connection URL for the Postgres database this application should use.
    pub database_url: DatabaseUrl,
    /// The Redis URI for rate limiting.
    pub redis_uri: RedisUri,
    /// The notification queue max messages per poll
    pub contacts_queue_max_messages: ContactsQueueMaxMessages,
    /// The notification queue wait time seconds
    pub contacts_queue_wait_time_seconds: ContactsQueueWaitTimeSeconds,
    /// The internal api key value.
    pub internal_api_key: InternalApiKey,
    /// PostHog project key for backend feature flags.
    pub posthog_api_key: PosthogApiKey,
    /// Where feature flags come from (`FEATURE_FLAGS_SOURCE`): `posthog`
    /// (unset, every deployed config) or `flagpig` (local stacks only).
    #[macro_config_default(feature_flags_outbound::FlagsSource::PostHog)]
    pub feature_flags_source: feature_flags_outbound::FlagsSource,
    /// Seconds between re-reads of polled and cached flags
    /// (`FEATURE_FLAGS_REFRESH_SECS`); unset keeps each reader's own interval.
    pub feature_flags_refresh_secs: Option<std::num::NonZeroU64>,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        macro_config::ConfigLoader::load::<Config>()
            .context("failed to load contacts service config")
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub fn new_testing() -> Self {
        Config {
            port: 0,
            environment: Environment::Local,
            database_url: DatabaseUrl::Comptime(""),
            redis_uri: RedisUri::Comptime(""),
            contacts_queue_max_messages: ContactsQueueMaxMessages::new_unset(),
            contacts_queue_wait_time_seconds: ContactsQueueWaitTimeSeconds::new_unset(),
            internal_api_key: InternalApiKey::Comptime(""),
            posthog_api_key: PosthogApiKey::Comptime(""),
            feature_flags_source: feature_flags_outbound::FlagsSource::PostHog,
            feature_flags_refresh_secs: None,
        }
    }
}
