//! What a host builds its one [`connectors_outbound::composition::Connectors`]
//! from: [`connectors_config_from_env`] for hosts that read the shared
//! AI-tools environment, and the pieces every host's configuration shares.

use anyhow::Context;
use macro_env::Environment;
use macro_env_var::maybe_env_var;
use secretsmanager_client::{SecretManager, SecretsManager};
use {
    connectors_outbound::composition::AesKey, connectors_outbound::composition::ConnectorConfig,
    connectors_outbound::composition::ConnectorsConfig,
    connectors_outbound::composition::OAuthClientMetadata,
    connectors_outbound::composition::PreRegisteredProviders,
    connectors_outbound::composition::SigningKey,
};

maybe_env_var! {
    struct ConnectorsEnv {
        /// Secrets Manager name (or local value) of the key native MCP
        /// servers' credentials are encrypted with.
        McpCredentialsKeySecretName,
    }
}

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
        connector: connector_config(environment).await?,
    }))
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

maybe_env_var! {
    struct ConnectorEnv {
        /// Macro's OAuth client id at the connector service. Unset: no
        /// connector, so no third-party apps.
        ConnectorClientId,
        /// The KMS key (id or ARN; ECC_NIST_P256, SIGN_VERIFY) Macro signs
        /// its client assertions and DPoP proofs with.
        ConnectorSigningKmsKeyId,
        /// Local stacks: the `kid` of `CONNECTOR_SIGNING_KEY`.
        ConnectorSigningKid,
        /// Local stacks: a P-256 PKCS#8 PEM to sign with in place of KMS.
        ConnectorSigningKey,
        /// The KMS key that seals each grant's refresh token.
        ConnectorGrantKmsKeyId,
        /// The connector's event signing keys (a JWKS), pinned. Unset: its
        /// pushed events are refused.
        ConnectorEventsJwks,
        /// Local stacks only: where the browser reaches the connector's
        /// authorize page when it poses as dev's host.
        ConnectorAuthorizeOrigin,
    }
}

/// A set, non-blank value of the connector's environment.
fn connector_value(value: Option<&str>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// The connector service as this host's OAuth client, or `None` without
/// `CONNECTOR_CLIENT_ID` (no connector, so no third-party apps). The signing
/// key is the KMS key in `CONNECTOR_SIGNING_KMS_KEY_ID`, or on a local stack
/// the PEM in `CONNECTOR_SIGNING_KEY` under `CONNECTOR_SIGNING_KID`.
pub async fn connector_config(environment: Environment) -> anyhow::Result<Option<ConnectorConfig>> {
    let env = ConnectorEnv::new();
    macro_rules! value {
        ($field:ident) => {
            connector_value(env.$field.as_ref().and_then(|value| value.value()))
        };
    }
    let Some(client_id) = value!(connector_client_id) else {
        return Ok(None);
    };
    let key = match (
        value!(connector_signing_kms_key_id),
        value!(connector_signing_kid),
        value!(connector_signing_key),
    ) {
        (Some(key_id), _, _) => SigningKey::Kms { key_id },
        (None, Some(kid), Some(pem)) if matches!(environment, Environment::Local) => {
            SigningKey::Pem {
                kid,
                pem: pem.replace("\\n", "\n"),
            }
        }
        _ => anyhow::bail!(
            "CONNECTOR_CLIENT_ID is set but no signing key is: set CONNECTOR_SIGNING_KMS_KEY_ID \
             (or, on a local stack, CONNECTOR_SIGNING_KID and CONNECTOR_SIGNING_KEY)"
        ),
    };
    let signer = connectors_outbound::composition::connector_signer(key)
        .await
        .map_err(|error| anyhow::anyhow!("the connector signing key is unusable: {error:?}"))?;
    let grant_key = value!(connector_grant_kms_key_id)
        .context("CONNECTOR_CLIENT_ID is set but CONNECTOR_GRANT_KMS_KEY_ID is not")?;
    let grant_cipher = connectors_outbound::connector::grant_cipher(grant_key)
        .await
        .map_err(|error| anyhow::anyhow!("the connector grant key is unusable: {error:?}"))?;
    let events_jwks = value!(connector_events_jwks)
        .map(|jwks| serde_json::from_str(&jwks))
        .transpose()
        .context("CONNECTOR_EVENTS_JWKS is not a JWKS")?;
    let authorize_origin = value!(connector_authorize_origin)
        .filter(|_| matches!(environment, Environment::Local))
        .map(|origin| url::Url::parse(&origin))
        .transpose()
        .context("CONNECTOR_AUTHORIZE_ORIGIN is not a URL")?;
    let issuer = url::Url::parse(service_urls::ConnectorIssuerUrl::new()?.as_str())
        .context("the connector issuer is not a URL")?;
    let api_url = url::Url::parse(service_urls::ConnectorApiUrl::new()?.as_str())
        .context("the connector API is not a URL")?;

    Ok(Some(ConnectorConfig {
        issuer,
        api_url,
        client_id,
        signer,
        redirect_uri: connectors_outbound::connector::redirect_uri(&app_origin()?)
            .context("the connector redirect URI is not a URL")?,
        events_jwks,
        grant_cipher,
        authorize_origin,
    }))
}
