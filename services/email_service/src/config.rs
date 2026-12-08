use anyhow::Context;
use macro_auth::InternalApiKey;
pub use macro_env::Environment;
use macro_env_var::{env_vars, maybe_env_vars};
use secretsmanager_client::LocalOrRemoteSecret;

#[cfg(test)]
mod test;

env_vars! {
    pub struct EmailServiceCloudfrontSignerPrivateKey;
    pub struct KafkaBrokers;
    pub struct MacroDbUrl;
    pub struct RedisUri;
    pub struct GmailGcpQueue;
    #[derive(Debug)]
    pub struct AttachmentBucket;
    pub struct NotificationsEnabled;
    pub struct AuthenticationServiceSecretKey;
    pub struct EmailServiceCloudfrontDistributionUrl;
    pub struct EmailServiceCloudfrontSignerPublicKeyId;
    /// deadsimple.email key for agent teammates' mailboxes. Local stacks get
    /// the fake vendor's key.
    pub struct DeadsimpleApiKey;
    /// Signing secret of the account-wide deadsimple.email webhook that tells
    /// email_service mail arrived (`tooling/scripts/register-deadsimple-webhook.sh`
    /// prints it once). Local stacks get the fake vendor's.
    pub struct DeadsimpleWebhookSecret;
    /// KMS key (alias) the IMAP engine encrypts saved mailbox passwords with:
    /// `alias/imap-credentials-<stack>`, created by the email-service stack.
    pub struct ImapCredentialKmsKeyId;
}

maybe_env_vars! {
    /// PostHog project key the Outlook sync's and the contacts list writes'
    /// feature flags are read with.
    pub struct PosthogApiKey;
    /// PostHog host; defaults to the project's US region.
    pub struct PosthogHost;
    /// Local-only map from a mail server's host:port to a lab container.
    pub struct ImapTestEndpointMap;
    /// Local-only PEM trust root for the lab's TLS certificates.
    pub struct ImapTestTrustRootPem;
}

#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// Admit new Outlook mailboxes; reconnects remain available while paused.
    #[macro_config_default(false)]
    pub outlook_connections_enabled: bool,
    /// Pause Outlook discovery, incremental import, contacts and subscriptions.
    #[macro_config_default(false)]
    pub outlook_sync_enabled: bool,
    /// Pause new provider writes; send outcome reconciliation always continues.
    #[macro_config_default(false)]
    pub outlook_writes_enabled: bool,
    /// Stop claiming Outlook import work (first imports and re-imports) while
    /// true; live changes keep importing. Read at startup, so a change takes
    /// effect when the pubsub workers restart.
    #[macro_config_default(false)]
    pub outlook_imports_paused: bool,
    /// Send Gmail label writes as `ModifyMessageLabelsBatch` queue messages.
    /// Enable only after every email-service pubsub worker runs a release that
    /// decodes them; older workers delete the batch form. Off, each message is
    /// its own `ModifyMessageLabels`.
    #[macro_config_default(false)]
    pub gmail_label_write_batches_enabled: bool,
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

    /// The GCP queue name that has the subscription that hits our webhook endpoint
    pub gmail_gcp_queue: GmailGcpQueue,

    /// The amount of time to delay processing of a sent message (undo send window) - default 10s
    #[macro_config_default(10)]
    pub sent_undo_delay_secs: u32,

    /// The SQS bucket for storing attachments
    pub attachment_bucket: AttachmentBucket,

    /// Notification-service functionality
    #[macro_config_default(true)]
    pub notifications_enabled: bool,

    /// The queue max messages per poll
    #[macro_config_default(10)]
    pub queue_max_messages: i32,

    /// The number of workers we spawn for backfill
    #[macro_config_default(25)]
    pub backfill_queue_workers: i32,

    /// The queue max messages per poll for backfill
    #[macro_config_default(1)]
    pub backfill_queue_max_messages: i32,

    /// The number of workers we spawn for the nightly crm cleanup queue
    #[macro_config_default(2)]
    pub crm_cleanup_queue_workers: i32,

    /// The queue max messages per poll for crm cleanup
    #[macro_config_default(10)]
    pub crm_cleanup_queue_max_messages: i32,

    /// CRM population workers per task. Each holds at most one database
    /// connection of its own pool; the fleet-wide population cap applies on
    /// top of this.
    #[macro_config_default(2)]
    pub crm_population_queue_workers: u32,

    /// The number of workers we spawn for gmail inbox sync
    #[macro_config_default(10)]
    pub inbox_sync_queue_workers: i32,

    /// The queue max messages per poll for gmail inbox sync
    #[macro_config_default(1)]
    pub inbox_sync_queue_max_messages: i32,

    /// The number of workers we spawn for gmail retry inbox sync
    #[macro_config_default(10)]
    pub inbox_sync_retry_queue_workers: i32,

    /// The queue max messages per poll for gmail retry inbox sync
    #[macro_config_default(1)]
    pub inbox_sync_retry_queue_max_messages: i32,

    /// The number of workers we spawn for gmail ops
    #[macro_config_default(5)]
    pub gmail_ops_queue_workers: i32,

    /// The queue max messages per poll for gmail ops
    #[macro_config_default(10)]
    pub gmail_ops_queue_max_messages: i32,

    /// The number of workers we spawn for gmail ops retry
    #[macro_config_default(2)]
    pub gmail_ops_retry_queue_workers: i32,

    /// The queue max messages per poll for gmail ops retry
    #[macro_config_default(10)]
    pub gmail_ops_retry_queue_max_messages: i32,

    /// The number of workers we spawn for sfs uploader
    #[macro_config_default(3)]
    pub sfs_uploader_workers: i32,

    /// The size of the sliding window for the Google Calendar rate limit.
    #[macro_config_default(60)]
    pub redis_rate_limit_window_secs: u32,

    /// The queue wait time seconds
    #[macro_config_default(20)]
    pub queue_wait_time_seconds: i32,

    /// The environment we are in
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,

    /// Serve the internal RPC API from a local process. The generated local
    /// stack enables it and supplies the leaf; plain local runs stay HTTP-only.
    /// Deployed environments always serve it.
    #[macro_config_default(false)]
    pub local_internal_rpc_enabled: bool,

    /// Auth service secret key, used for internal access
    pub authentication_service_secret_key: LocalOrRemoteSecret<AuthenticationServiceSecretKey>,

    // The URL for cloudfront
    pub email_service_cloudfront_distribution_url: EmailServiceCloudfrontDistributionUrl,

    // The secret for the cloudfront private key
    pub email_service_cloudfront_signer_private_key:
        LocalOrRemoteSecret<EmailServiceCloudfrontSignerPrivateKey>,

    // The public key for cloudfront
    pub email_service_cloudfront_signer_public_key_id: EmailServiceCloudfrontSignerPublicKeyId,

    // How long presigned urls should be valid for attachments
    #[macro_config_default(3600)]
    pub email_service_presigned_url_ttl_secs: u64,

    /// The internal api key
    pub internal_api_key: InternalApiKey,

    /// PostHog project key (optional). Without one, the Outlook sync's and
    /// the contacts list writes' feature flags read off.
    pub posthog_api_key: PosthogApiKey,

    /// PostHog host (optional).
    pub posthog_host: PosthogHost,

    /// deadsimple.email key (see [`DeadsimpleApiKey`]).
    pub deadsimple_api_key: DeadsimpleApiKey,

    /// deadsimple.email webhook signing secret (see [`DeadsimpleWebhookSecret`]).
    pub deadsimple_webhook_secret: DeadsimpleWebhookSecret,

    /// IMAP credential key (see [`ImapCredentialKmsKeyId`]).
    pub imap_credential_kms_key_id: ImapCredentialKmsKeyId,

    /// Local IMAP lab endpoint overrides; refused outside the local environment.
    pub imap_test_endpoint_map: ImapTestEndpointMap,

    /// Local IMAP lab trust root; refused outside the local environment.
    pub imap_test_trust_root_pem: ImapTestTrustRootPem,
}

/// A local HTTP-only process may omit all RPC credentials. Reject partial or
/// unreadable inputs without including their contents in the error.
pub(crate) fn should_serve_internal_rpc(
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
                "{key} is set while local email service RPC is disabled. Set LOCAL_INTERNAL_RPC_ENABLED=true with all RPC credentials, or remove the RPC credentials."
            );
        }
    }

    Ok(false)
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        macro_config::ConfigLoader::load::<Config>().context("failed to load config")
    }

    /// The PostHog project key, when one is configured. A blank value counts
    /// as none.
    pub fn posthog_api_key(&self) -> Option<&str> {
        self.posthog_api_key
            .value()
            .filter(|value| !value.trim().is_empty())
    }
}
