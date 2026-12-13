//! The service's configuration, read once at startup.

use datastore_env_vars::{DatabaseUrl, RedisUri};
use macro_auth::InternalApiKey;
use macro_env::Environment;
use macro_env_var::env_vars;

env_vars! {
    /// Comma-separated Kafka bootstrap servers.
    pub struct KafkaBrokers;
    /// PostHog project key for the stream-switch flags.
    pub struct PosthogApiKey;
}

/// Everything the event stream service reads from its environment.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// The port the HTTP server listens on.
    #[macro_config_default(8080)]
    pub port: u16,
    /// The environment this process runs in.
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// MacroDB connection URL (audiences, webhooks, MCP Events subscriptions,
    /// bots, GitHub claims).
    pub database_url: DatabaseUrl,
    /// Redis URI for the per-user stream limit.
    pub redis_uri: RedisUri,
    /// Kafka bootstrap servers.
    pub kafka_brokers: KafkaBrokers,
    /// Key internal callers authenticate with. An internal credential opens
    /// only `POST /events/stream`, as the user it names (the MCP server's
    /// MCP Events push mode).
    pub internal_api_key: InternalApiKey,
    /// PostHog project key.
    pub posthog_api_key: PosthogApiKey,
    /// Where feature flags come from (`FEATURE_FLAGS_SOURCE`): `posthog`
    /// (unset, every deployed config) or `flagpig` (local stacks only).
    #[macro_config_default(feature_flags_outbound::FlagsSource::PostHog)]
    pub feature_flags_source: feature_flags_outbound::FlagsSource,
    /// Seconds between re-reads of polled and cached flags
    /// (`FEATURE_FLAGS_REFRESH_SECS`); unset keeps each reader's own interval.
    pub feature_flags_refresh_secs: Option<std::num::NonZeroU64>,
}
