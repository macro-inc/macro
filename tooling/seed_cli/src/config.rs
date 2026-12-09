//! Typed runtime configuration loaded once during CLI composition.

use lexical_client::LexicalClient;
use macro_env_var::{env_var, maybe_env_vars};
use sync_service_client::SyncServiceClient;

use crate::core::target::{RawStackConfig, ResolvedStackTarget};
use crate::service::{auth::Auth, db::Db, s3::S3};

env_var! {
    pub struct EnvVars {
        /// macrodb url
        pub DatabaseUrl,
        /// fusionauth url
        pub FusionauthBaseUrl,
        /// fusionauth api key
        pub FusionauthApiKeySecretKey,
        /// fusionauth client id
        pub FusionauthClientId,
        /// fusionauth client secret key
        pub FusionauthClientSecretKey,
        /// Fusionauth oauth redirect uri
        pub FusionauthOauthRedirectUri,
        /// The document storage bucket
        pub DocumentStorageBucket,
    }
}

maybe_env_vars! {
    /// Runtime environment marker; when set, seed_cli only allows `local`.
    pub struct Environment;
    /// LocalStack endpoint URL (required for stack commands so S3 never hits real AWS).
    pub struct LocalAwsUrl;
    /// Explicit local opt-in for destructive scenario `apply` and `reset`.
    pub struct LocalSeed;
    /// Explicit local opt-in for destructive `scenario local-e2e-smoke`.
    pub struct LocalE2eSeed;
    /// sync-service base url (markdown document content lives there)
    pub struct SyncServiceUrl;
    /// lexical-service base url (markdown -> loro snapshot conversion)
    pub struct LexicalServiceUrl;
    /// internal auth key shared by sync/lexical locally
    pub struct InternalApiSecretKey;
    /// HTTPS proxy port, for the per-persona URLs apply prints
    pub struct ProxyPort;
    /// Google OAuth client id for the gmail entity (local Internal client)
    pub struct GoogleClientId;
    /// Google OAuth client secret for the gmail entity (in local mode this
    /// env var holds the secret value itself)
    pub struct GoogleClientSecretKey;
    /// JSON map of test-account email -> refresh token for the gmail entity
    pub struct GmailTestAccountTokens;
    /// GCP service-account key JSON for `gmail forward` (Pub/Sub subscriber)
    pub struct GmailForwarderSaKey;
}

impl EnvVars {
    /// Collect required and optional stack env vars once into a pure raw config struct.
    pub fn to_raw_stack_config(&self) -> RawStackConfig {
        RawStackConfig {
            environment: Environment::new().map(|value| value.to_string()),
            database_url: self.database_url.to_string(),
            fusionauth_base_url: self.fusionauth_base_url.to_string(),
            local_aws_url: LocalAwsUrl::new().map(|value| value.to_string()),
            sync_service_url: SyncServiceUrl::new().map(|value| value.to_string()),
            lexical_service_url: LexicalServiceUrl::new().map(|value| value.to_string()),
            proxy_port: ProxyPort::new().map(|value| value.to_string()),
            local_seed: LocalSeed::new().map(|value| value.to_string()),
            local_e2e_seed: LocalE2eSeed::new().map(|value| value.to_string()),
        }
    }
}

/// Clients for initializing native markdown document content.
pub struct DocContentClients {
    /// Converts markdown to a loro snapshot.
    pub lexical: LexicalClient,
    /// Boots the document's durable object from a snapshot.
    pub sync: SyncServiceClient,
}

impl DocContentClients {
    /// Build the clients from validated local URLs when both are configured.
    pub fn from_resolved(target: &ResolvedStackTarget) -> Option<Self> {
        let sync_url = target.sync_service_url.as_ref()?;
        let lexical_url = target.lexical_service_url.as_ref()?;
        let auth_key = InternalApiSecretKey::new()
            .map(|key| key.to_string())
            .unwrap_or_else(|| "local".to_string());
        Some(Self {
            lexical: LexicalClient::new(
                auth_key.clone(),
                lexical_url.as_str().trim_end_matches('/').to_owned(),
            ),
            sync: SyncServiceClient::new(
                auth_key,
                sync_url.as_str().trim_end_matches('/').to_owned(),
            ),
        })
    }
}

/// The context containing everything we need to use in the CLI.
pub struct SeedCliContext {
    /// Database connection to macrodb.
    pub db: Db,
    /// Fusionauth client.
    pub fusionauth_client: Auth,
    /// S3 client pointed at verified LocalStack.
    pub s3: S3,
    /// Markdown content clients; absent when sync/lexical env vars are unset.
    pub doc_content: Option<DocContentClients>,
    /// Validated reverse-proxy port for printed local persona links.
    pub proxy_port: u16,
}
