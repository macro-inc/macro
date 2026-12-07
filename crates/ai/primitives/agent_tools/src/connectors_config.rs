//! What a host builds its one [`connectors_outbound::composition::Connectors`]
//! from: [`connectors_config_from_env`] for hosts that read the shared
//! AI-tools environment, and the pieces every host's configuration shares.

use anyhow::Context;
use macro_env::Environment;
use macro_env_var::maybe_env_var;
use secretsmanager_client::{SecretManager, SecretsManager};
use {
    connectors_outbound::composition::AesKey, connectors_outbound::composition::ConnectConfig,
    connectors_outbound::composition::ConnectorsConfig,
    connectors_outbound::composition::FeatureFlagsConfig,
    connectors_outbound::composition::OAuthClientMetadata,
    connectors_outbound::composition::PreRegisteredProviders,
};

maybe_env_var! {
    struct ConnectorsEnv {
        /// Secrets Manager name (or local value) of the key native MCP
        /// servers' credentials are encrypted with.
        McpCredentialsKeySecretName,
        /// Macro's customer key for the Macro Connect API.
        ConnectCustomerKey,
        /// PostHog project token.
        PosthogApiKey,
        /// Regional PostHog origin; defaults to the US origin.
        PosthogHost,
    }
}

/// PostHog's US ingestion origin, used when `POSTHOG_HOST` is unset.
const DEFAULT_POSTHOG_HOST: &str = "https://us.i.posthog.com";

/// The connectors configuration of a host that reads the shared AI-tools
/// environment, or `None` without the MCP credentials key (no connectors on
/// that host).
pub async fn connectors_config_from_env(
    environment: Environment,
) -> anyhow::Result<Option<ConnectorsConfig>> {
    let env = ConnectorsEnv::new();
    // A set but blank variable is unset.
    macro_rules! value {
        ($field:ident) => {
            env.$field
                .as_ref()
                .and_then(|value| value.value())
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned)
        };
    }
    let Some(secret_name) = value!(mcp_credentials_key_secret_name) else {
        tracing::warn!("MCP_CREDENTIALS_KEY_SECRET_NAME is unset: this host has no connectors");
        return Ok(None);
    };
    let secrets = SecretsManager::new(aws_sdk_secretsmanager::Client::new(
        &macro_aws_config::get_macro_aws_config().await,
    ));
    let key = secrets
        .get_maybe_secret_value(environment, secret_name.as_str())
        .await
        .context("failed to load MCP credentials encryption key")?;
    let mcp_credentials_key =
        AesKey::try_from(key.as_ref()).context("invalid MCP credentials encryption key")?;

    Ok(Some(ConnectorsConfig {
        environment,
        app_origin: app_origin()?,
        mcp_credentials_key,
        mcp_oauth_client: mcp_oauth_client()?,
        mcp_pre_registered: pre_registered_providers(),
        connect: connect_config(value!(connect_customer_key).as_deref())?,
        feature_flags: feature_flags_config(
            value!(posthog_api_key).as_deref(),
            value!(posthog_host).as_deref(),
        ),
    }))
}

/// Macro Connect for `customer_key`, or `None` without a key (Connect off).
/// Connect sends consent back to the cognition service's callback page,
/// whichever host builds it.
pub fn connect_config(customer_key: Option<&str>) -> anyhow::Result<Option<ConnectConfig>> {
    let Some(customer_key) = customer_key.filter(|key| !key.trim().is_empty()) else {
        return Ok(None);
    };
    Ok(Some(ConnectConfig {
        api_url: service_urls::ConnectApiUrl::new()?.to_string(),
        customer_key: customer_key.to_owned(),
        callback_url: connect_callback_url()?,
    }))
}

/// Where Macro Connect sends the browser after consent.
fn connect_callback_url() -> anyhow::Result<url::Url> {
    let public_url = service_urls::CognitionPublicUrl::new()?;
    url::Url::parse(&format!(
        "{}/pipedream/mcp/connect/callback",
        public_url.as_str().trim_end_matches('/')
    ))
    .context("Connect callback is not a URL")
}

/// The OAuth client Macro signs in to users' MCP servers as: its metadata
/// document and callback are served by cognition's public origin.
pub fn mcp_oauth_client() -> anyhow::Result<OAuthClientMetadata> {
    let public_url = service_urls::CognitionPublicUrl::new()?;
    let public_url = public_url.as_str().trim_end_matches('/');
    Ok(OAuthClientMetadata::new(
        format!("{public_url}/mcp/servers/auth/client-metadata"),
        format!("{public_url}/mcp/servers/auth/callback"),
    ))
}

/// The web app's origin, where a user links GitHub.
pub fn app_origin() -> anyhow::Result<url::Url> {
    let origin = service_urls::AppServiceUrl::new()?;
    url::Url::parse(origin.as_str()).context("the app origin is not a URL")
}

/// The MCP servers Macro holds a registered OAuth client for. A host without
/// their credentials signs in to none of them with one.
pub fn pre_registered_providers() -> PreRegisteredProviders {
    PreRegisteredProviders::from_env().unwrap_or_else(|error| {
        tracing::info!(error = ?error, "pre-registered MCP providers are not configured on this host");
        PreRegisteredProviders::empty()
    })
}

/// The PostHog project the rollout flag is read from, or `None` without a
/// project token: nobody is on Macro Connect.
pub fn feature_flags_config(
    api_key: Option<&str>,
    host: Option<&str>,
) -> Option<FeatureFlagsConfig> {
    let api_key = api_key.filter(|key| !key.trim().is_empty())?;
    Some(FeatureFlagsConfig {
        host: host
            .filter(|host| !host.trim().is_empty())
            .unwrap_or(DEFAULT_POSTHOG_HOST)
            .to_owned(),
        api_key: api_key.to_owned(),
    })
}
