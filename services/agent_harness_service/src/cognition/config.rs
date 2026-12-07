use anyhow::Context;
use entity_registry_core::NonUserOwners;
use macro_auth::InternalApiKey;
pub use macro_env::Environment;
use macro_env_var::{env_vars, maybe_env_vars};
use secretsmanager_client::LocalOrRemoteSecret;
use service_urls::AiEditingWorkerUrl;

use crate::cognition::core::constants::DEFAULT_DOCUMENT_BATCH_LIMIT;

#[cfg(test)]
mod test;

env_vars!(
    pub struct DatabaseUrl;
    pub struct DocumentStorageBucket;
    pub struct DocumentStorageServiceAuthKey;
    pub struct SyncServiceAuthKey;
    pub struct AuthenticationServiceUrl;
    pub struct AuthenticationServiceSecretKey;
    pub struct RedisHost;
    pub struct DocxDocumentUploadBucket;
    pub struct DocumentStorageServiceCloudfrontDistributionUrl;
    pub struct DocumentStorageServiceCloudfrontSignerPublicKeyId;
    pub struct DocumentStorageServiceCloudfrontSignerPrivateKey;
    pub struct McpCredentialsKeySecretName;
    pub struct DocumentPermissionJwt;
    /// Comma-separated Kafka bootstrap servers for the macro event broker.
    pub struct KafkaBrokers;
);

maybe_env_vars!(
    pub struct DocumentBatchLimit;
    /// Rollout gate for entities owned by bots or teams.
    pub struct EnableNonUserOwners;
    /// PostHog project token. When unset, integration analytics are not sent.
    pub struct PosthogApiKey;
    /// PostHog ingestion origin. Falls back to the US origin when unset.
    pub struct PosthogHost;
    /// The bare id of the KMS key connector tokens are signed with
    /// (hosted environments). Turns the connector service on; refused with
    /// a local key.
    pub struct ConnectorTokenKmsKeyId;
    /// The id of the local key connector tokens are signed with. With
    /// `CONNECTOR_TOKEN_SIGNING_KEY`, turns the connector service on.
    pub struct ConnectorTokenSigningKid;
    /// The key connector tokens are signed with, a PKCS#8 PEM.
    pub struct ConnectorTokenSigningKey;
    /// The audience of minted connector tokens in place of the
    /// environment's own, so a local stack can call a deployed connector
    /// service. Refused outside `ENVIRONMENT=local`.
    pub struct ConnectorTokenAudience;
    /// The origin the connector service's hosted flows end at in place of
    /// the app's: a local stack's recorder. Refused outside
    /// `ENVIRONMENT=local`.
    pub struct ConnectorCallbackOrigin;
    /// The secret the connector service signs its events with. Unset, the
    /// events route is not mounted.
    pub struct ConnectorEventsSigningSecret;
    /// `true` turns the connector service's rollout on for everyone on a
    /// local stack, which has no PostHog project to read it from. Refused
    /// outside `ENVIRONMENT=local`.
    pub struct ConnectorServiceLocalRollout;
);

/// The configuration parameters for the application.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// Default-off quota admission and prospective usage counting.
    #[macro_config_default(ai_usage_core::AiUsageEnforcement::Disabled)]
    pub enable_ai_usage_enforcement: ai_usage_core::AiUsageEnforcement,
    /// Default-off settlement of usage past allowances. When enabled, counted
    /// usage recorded here asks the authentication service to settle; that
    /// service's own policy decides whether it does.
    #[macro_config_default(ai_billing_core::AiUsageBilling::Disabled)]
    pub enable_ai_usage_billing: ai_billing_core::AiUsageBilling,
    /// Optional TypeSafe credential for named decisions.
    /// Without it, these endpoints respond with 503.
    pub typesafe_api_key: jev_classifier_outbound::TypesafeApiKey,
    /// The free plan's hard monthly AI cap, in cents at provider cost.
    /// Mandatory; set in Doppler.
    pub ai_usage_free_included_allowance_cents: ai_billing_core::IncludedAllowanceCents,
    /// In-plan AI allowance per Premium seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_included_allowance_cents: ai_billing_core::IncludedAllowanceCents,
    /// In-plan AI allowance per Business seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_business_included_allowance_cents: ai_billing_core::IncludedAllowanceCents,
    /// In-plan AI allowance per Max seat per period, in cents at provider
    /// cost. Mandatory; set in Doppler.
    pub ai_usage_max_included_allowance_cents: ai_billing_core::IncludedAllowanceCents,
    /// Markup on paid AI usage past the allowance, as a whole percent of
    /// provider cost. Mandatory; set in Doppler.
    pub ai_usage_overage_markup_percent: ai_billing_core::OverageMarkupPercent,
    /// The connection URL for the Postgres database this application should use.
    pub database_url: DatabaseUrl,
    /// The port to listen for HTTP requests on.
    #[macro_config_default(8080)]
    pub port: usize,
    /// The environment we are in
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// The maximum number of results in a document query
    #[macro_config_default(DEFAULT_DOCUMENT_BATCH_LIMIT)]
    pub document_batch_limit: i64,
    /// document storage bucket
    pub document_storage_bucket: DocumentStorageBucket,
    /// document storage service auth key
    pub document_storage_service_auth_key: DocumentStorageServiceAuthKey,
    pub sync_service_auth_key: LocalOrRemoteSecret<SyncServiceAuthKey>,
    /// Authentication service key or deployed Secrets Manager name.
    pub authentication_service_secret_key: LocalOrRemoteSecret<AuthenticationServiceSecretKey>,
    /// Redis host for stream service
    pub redis_host: RedisHost,
    /// The S3 bucket for DOCX document uploads
    pub docx_document_upload_bucket: DocxDocumentUploadBucket,
    /// CloudFront distribution URL for document storage
    pub document_storage_service_cloudfront_distribution_url:
        DocumentStorageServiceCloudfrontDistributionUrl,
    /// CloudFront signer public key ID
    pub document_storage_service_cloudfront_signer_public_key_id:
        DocumentStorageServiceCloudfrontSignerPublicKeyId,
    /// CloudFront signer private key (secret name or value)
    pub document_storage_service_cloudfront_signer_private_key:
        LocalOrRemoteSecret<DocumentStorageServiceCloudfrontSignerPrivateKey>,
    /// MCP credentials encryption key (base64-encoded, secret name or value)
    pub mcp_credentials_key_secret_name: LocalOrRemoteSecret<McpCredentialsKeySecretName>,
    /// PostHog project token for integration connect/disconnect analytics.
    pub posthog_api_key: PosthogApiKey,
    /// PostHog ingestion origin for integration analytics.
    pub posthog_host: PosthogHost,
    /// The KMS key connector tokens are signed with.
    pub connector_token_kms_key_id: ConnectorTokenKmsKeyId,
    /// The local connector token signing key's id.
    pub connector_token_signing_kid: ConnectorTokenSigningKid,
    /// The connector token signing key (PKCS#8 PEM).
    pub connector_token_signing_key: ConnectorTokenSigningKey,
    /// The connector tokens' audience, overridden on a local stack.
    pub connector_token_audience: ConnectorTokenAudience,
    /// Where hosted flows end instead of the app origin, on a local stack.
    pub connector_callback_origin: ConnectorCallbackOrigin,
    /// The secret the connector service's events are signed with.
    pub connector_events_signing_secret: ConnectorEventsSigningSecret,
    /// The connector service's rollout on for everyone, locally.
    pub connector_service_local_rollout: ConnectorServiceLocalRollout,
    /// The internal api key
    pub internal_api_key: InternalApiKey,
    /// AI editing worker URL
    #[macro_config_default(AiEditingWorkerUrl::unwrap_new().to_string())]
    pub ai_editing_worker_url: String,
    /// JWT secret for minting document permission tokens for the editing worker.
    pub document_permission_jwt: DocumentPermissionJwt,
    /// Comma-separated Kafka bootstrap servers for the macro event broker.
    pub kafka_brokers: KafkaBrokers,
    /// Lets a team-scoped bot with no acting user own the chats it creates.
    pub enable_non_user_owners: EnableNonUserOwners,
}

impl Config {
    /// The AI pricing every billing component is composed with. Every value
    /// is validated when the configuration loads.
    pub fn ai_pricing(&self) -> ai_billing_core::AiPricing {
        ai_billing_core::AiPricing::new(
            ai_billing_core::PlanAllowances {
                free: self.ai_usage_free_included_allowance_cents,
                premium: self.ai_usage_included_allowance_cents,
                business: self.ai_usage_business_included_allowance_cents,
                max: self.ai_usage_max_included_allowance_cents,
            },
            self.ai_usage_overage_markup_percent,
        )
    }

    #[tracing::instrument(err, skip_all)]
    pub fn from_env() -> anyhow::Result<Self> {
        let enforcement = ai_usage_outbound::config::load_ai_usage_enforcement()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let billing = ai_billing_outbound::config::load_ai_usage_billing()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let mut config =
            macro_config::ConfigLoader::load::<Config>().context("failed to load config")?;
        config.enable_ai_usage_enforcement = enforcement;
        config.enable_ai_usage_billing = billing;
        Ok(config)
    }

    /// What this process's one connectors composition is built from. Call
    /// it on a configuration whose secrets are resolved. Connector tokens
    /// carry `token_issuer`, the issuer of the Macro API tokens this process
    /// mints; a KMS signing key is reached with `aws`.
    pub fn connectors_config(
        &self,
        token_issuer: &str,
        aws: &macro_aws_config::SdkConfig,
    ) -> anyhow::Result<connectors_outbound::composition::ConnectorsConfig> {
        let mcp_credentials_key = connectors_outbound::composition::AesKey::try_from(
            self.mcp_credentials_key_secret_name.as_ref(),
        )
        .context("invalid MCP credentials encryption key")?;
        Ok(connectors_outbound::composition::ConnectorsConfig {
            environment: self.environment,
            app_origin: agent_tools::connectors_config::app_origin()?,
            mcp_credentials_key,
            mcp_oauth_client: agent_tools::connectors_config::mcp_oauth_client()?,
            mcp_pre_registered: connectors_outbound::composition::PreRegisteredProviders::from_env(
            )?,
            feature_flags: agent_tools::connectors_config::feature_flags_config(
                self.posthog_api_key.value(),
                self.posthog_host.value(),
            ),
            connector_service: agent_tools::connectors_config::connector_service_config(
                agent_tools::connectors_config::ConnectorTokenKeys {
                    kms_key_id: self.connector_token_kms_key_id.value().map(str::to_owned),
                    signing_kid: self.connector_token_signing_kid.value().map(str::to_owned),
                    signing_key: self.connector_token_signing_key.value().map(str::to_owned),
                },
                Some(token_issuer.to_owned()),
                agent_tools::connectors_config::connector_token_audience(
                    self.environment,
                    self.connector_token_audience.value(),
                )?,
                agent_tools::connectors_config::connector_callback_origin(
                    self.environment,
                    self.connector_callback_origin.value(),
                )?,
                aws,
            )?,
            connector_service_local_rollout:
                agent_tools::connectors_config::connector_service_local_rollout(
                    self.connector_service_local_rollout.value(),
                )?,
        })
    }

    pub fn non_user_owners(&self) -> anyhow::Result<NonUserOwners> {
        NonUserOwners::from_config_value(self.enable_non_user_owners.value())
            .context("ENABLE_NON_USER_OWNERS must be `true` or `false`")
    }

    #[cfg(test)]
    pub fn new_empty_for_test() -> Self {
        Config {
            enable_ai_usage_enforcement: ai_usage_core::AiUsageEnforcement::Disabled,
            enable_ai_usage_billing: ai_billing_core::AiUsageBilling::Disabled,
            typesafe_api_key: jev_classifier_outbound::TypesafeApiKey::Unset,
            ai_usage_free_included_allowance_cents: ai_billing_core::IncludedAllowanceCents::new(
                500,
            )
            .unwrap(),
            ai_usage_included_allowance_cents: ai_billing_core::IncludedAllowanceCents::new(2_000)
                .unwrap(),
            ai_usage_business_included_allowance_cents:
                ai_billing_core::IncludedAllowanceCents::new(6_000).unwrap(),
            ai_usage_max_included_allowance_cents: ai_billing_core::IncludedAllowanceCents::new(
                10_000,
            )
            .unwrap(),
            ai_usage_overage_markup_percent: ai_billing_core::OverageMarkupPercent::new(5).unwrap(),
            environment: Environment::Local,
            database_url: DatabaseUrl::Comptime("DATABASE_URL"),
            port: Default::default(),
            document_batch_limit: DEFAULT_DOCUMENT_BATCH_LIMIT,
            document_storage_bucket: DocumentStorageBucket::Comptime("DOCUMENT_STORAGE_BUCKET"),
            document_storage_service_auth_key: DocumentStorageServiceAuthKey::Comptime(
                "DOCUMENT_STORAGE_SERVICE_AUTH_KEY",
            ),
            sync_service_auth_key: LocalOrRemoteSecret::Local(SyncServiceAuthKey::Comptime(
                "SYNC_SERVICE_AUTH_KEY",
            )),
            authentication_service_secret_key: LocalOrRemoteSecret::Local(
                AuthenticationServiceSecretKey::Comptime("AUTHENTICATION_SERVICE_SECRET_KEY"),
            ),
            redis_host: RedisHost::Comptime("REDIS_HOST"),
            docx_document_upload_bucket: DocxDocumentUploadBucket::Comptime(
                "DOCX_DOCUMENT_UPLOAD_BUCKET",
            ),
            document_storage_service_cloudfront_distribution_url:
                DocumentStorageServiceCloudfrontDistributionUrl::Comptime(
                    "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_DISTRIBUTION_URL",
                ),
            document_storage_service_cloudfront_signer_public_key_id:
                DocumentStorageServiceCloudfrontSignerPublicKeyId::Comptime(
                    "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PUBLIC_KEY_ID",
                ),
            document_storage_service_cloudfront_signer_private_key: LocalOrRemoteSecret::Local(
                DocumentStorageServiceCloudfrontSignerPrivateKey::Comptime(
                    "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY",
                ),
            ),
            mcp_credentials_key_secret_name: LocalOrRemoteSecret::Local(
                McpCredentialsKeySecretName::Comptime("MCP_CREDENTIALS_KEY_SECRET_NAME"),
            ),
            posthog_api_key: PosthogApiKey::Unset,
            posthog_host: PosthogHost::Unset,
            connector_token_kms_key_id: ConnectorTokenKmsKeyId::Unset,
            connector_token_signing_kid: ConnectorTokenSigningKid::Unset,
            connector_token_signing_key: ConnectorTokenSigningKey::Unset,
            connector_token_audience: ConnectorTokenAudience::Unset,
            connector_callback_origin: ConnectorCallbackOrigin::Unset,
            connector_events_signing_secret: ConnectorEventsSigningSecret::Unset,
            connector_service_local_rollout: ConnectorServiceLocalRollout::Unset,
            internal_api_key: InternalApiKey::Comptime(""),
            ai_editing_worker_url: AiEditingWorkerUrl::unwrap_new().to_string(),
            document_permission_jwt: DocumentPermissionJwt::Comptime("DOCUMENT_PERMISSION_JWT"),
            kafka_brokers: KafkaBrokers::Comptime("localhost:9092"),
            enable_non_user_owners: EnableNonUserOwners::Unset,
        }
    }
}
