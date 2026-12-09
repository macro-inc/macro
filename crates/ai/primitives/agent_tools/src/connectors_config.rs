//! What a host builds its one [`connectors_outbound::composition::Connectors`]
//! from: [`connectors_config_from_env`] for hosts that read the shared
//! AI-tools environment, and the pieces every host's configuration shares.

use anyhow::Context;
use macro_env::Environment;
use macro_env_var::maybe_env_var;
use secretsmanager_client::{SecretManager, SecretsManager};
use {
    connectors_outbound::composition::AesKey, connectors_outbound::composition::ComposioConfig,
    connectors_outbound::composition::ComposioSettings,
    connectors_outbound::composition::ConnectorConfig,
    connectors_outbound::composition::ConnectorsConfig,
    connectors_outbound::composition::FeatureFlagsConfig,
    connectors_outbound::composition::NangoConfig, connectors_outbound::composition::NangoSettings,
    connectors_outbound::composition::OAuthClientMetadata,
    connectors_outbound::composition::PIPEDREAM_DEFAULT_API_URL,
    connectors_outbound::composition::PIPEDREAM_DEFAULT_MCP_URL,
    connectors_outbound::composition::PipedreamConfig,
    connectors_outbound::composition::PipedreamSettings,
    connectors_outbound::composition::PreRegisteredProviders,
    connectors_outbound::composition::SigningKey,
};

maybe_env_var! {
    struct ConnectorsEnv {
        /// Secrets Manager name (or local value) of the key native MCP
        /// servers' credentials are encrypted with.
        McpCredentialsKeySecretName,
        /// OAuth client ID for the Pipedream API.
        PipedreamClientId,
        /// OAuth client secret for the Pipedream API.
        PipedreamClientSecret,
        /// The Pipedream Connect project ID (`proj_...`).
        PipedreamProjectId,
        /// The Pipedream project environment (`development` or `production`).
        PipedreamEnvironment,
        /// Base URL of the Pipedream API.
        PipedreamApiUrl,
        /// Base URL of the Pipedream MCP server.
        PipedreamMcpUrl,
        /// The Nango environment's secret API key. Unset: no Nango.
        NangoSecretKey,
        /// Nango's allowlist as JSON; unset: the defaults.
        NangoApps,
        /// The Composio project's API key. Unset: no Composio.
        ComposioApiKey,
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
///
/// Such a host serves no connect flow, so Pipedream gets no allowed origins
/// and no webhook.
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

    let pipedream = pipedream_settings(
        environment,
        PipedreamEnvValues {
            client_id: value!(pipedream_client_id),
            client_secret: value!(pipedream_client_secret),
            project_id: value!(pipedream_project_id),
            environment: value!(pipedream_environment),
            api_url: value!(pipedream_api_url),
            mcp_url: value!(pipedream_mcp_url),
        },
        Vec::new(),
        None,
    );

    Ok(Some(ConnectorsConfig {
        environment,
        app_origin: app_origin()?,
        mcp_credentials_key,
        mcp_oauth_client: mcp_oauth_client()?,
        mcp_pre_registered: pre_registered_providers(),
        pipedream,
        nango: nango_settings(NangoEnvValues {
            secret_key: value!(nango_secret_key),
            apps: value!(nango_apps),
        })?,
        composio: composio_settings(ComposioEnvValues {
            api_key: value!(composio_api_key),
        })?,
        connector: connector_config(environment).await?,
        connect_v2_local_rollout: connect_v2_local_rollout(environment)?,
        nango_local_rollout: nango_local_rollout(environment)?,
        composio_local_rollout: composio_local_rollout(environment)?,
        // Only the agent harness publishes the client's keys.
        client_jwks: None,
        feature_flags: feature_flags_config(
            value!(posthog_api_key).as_deref(),
            value!(posthog_host).as_deref(),
        ),
    }))
}

/// A host's Pipedream values, as read from its configuration.
#[derive(Default)]
pub struct PipedreamEnvValues {
    /// `PIPEDREAM_CLIENT_ID`.
    pub client_id: Option<String>,
    /// `PIPEDREAM_CLIENT_SECRET`.
    pub client_secret: Option<String>,
    /// `PIPEDREAM_PROJECT_ID`.
    pub project_id: Option<String>,
    /// `PIPEDREAM_ENVIRONMENT`; by default `production` in production and
    /// `development` elsewhere.
    pub environment: Option<String>,
    /// `PIPEDREAM_API_URL`.
    pub api_url: Option<String>,
    /// `PIPEDREAM_MCP_URL`.
    pub mcp_url: Option<String>,
}

/// Pipedream's settings, or `None` without a complete set of credentials:
/// an app cannot be half-connected.
pub fn pipedream_settings(
    environment: Environment,
    values: PipedreamEnvValues,
    allowed_origins: Vec<String>,
    webhook_uri: Option<String>,
) -> Option<PipedreamSettings> {
    let (Some(client_id), Some(client_secret), Some(project_id)) =
        (values.client_id, values.client_secret, values.project_id)
    else {
        tracing::info!("Pipedream credentials not set; Pipedream connectors disabled");
        return None;
    };
    Some(PipedreamSettings {
        client: PipedreamConfig {
            client_id,
            client_secret,
            project_id,
            environment: values.environment.unwrap_or_else(|| match environment {
                Environment::Production => "production".to_owned(),
                Environment::Develop | Environment::Local => "development".to_owned(),
            }),
            allowed_origins,
            api_url: values
                .api_url
                .unwrap_or_else(|| PIPEDREAM_DEFAULT_API_URL.to_owned()),
            mcp_url: values
                .mcp_url
                .unwrap_or_else(|| PIPEDREAM_DEFAULT_MCP_URL.to_owned()),
        },
        webhook_uri,
    })
}

/// A host's Nango values, as read from its configuration.
#[derive(Default)]
pub struct NangoEnvValues {
    /// `NANGO_SECRET_KEY`: the Nango environment's secret API key.
    pub secret_key: Option<String>,
    /// `NANGO_APPS`: the allowlist as JSON, each app slug to its
    /// `integration_key`, `api_base` and `precedence` (`over_connector` or
    /// `under_connector`).
    pub apps: Option<String>,
}

/// Nango's settings, or `None` without a secret key (no Nango). A
/// malformed `NANGO_APPS` is an error, so a bad value stops startup rather
/// than silently dropping an app.
pub fn nango_settings(values: NangoEnvValues) -> anyhow::Result<Option<NangoSettings>> {
    let Some(secret_key) = values.secret_key.filter(|key| !key.trim().is_empty()) else {
        tracing::info!("Nango key not set; Nango connectors disabled");
        return Ok(None);
    };
    let apps = match values.apps.filter(|apps| !apps.trim().is_empty()) {
        Some(json) => connectors_outbound::composition::parse_nango_apps(&json)
            .map_err(|error| anyhow::anyhow!("NANGO_APPS is malformed: {error}"))?,
        None => connectors_outbound::composition::nango_default_apps(),
    };
    let api_url = url::Url::parse(service_urls::NangoApiUrl::new()?.as_str())
        .context("the Nango API is not a URL")?;

    Ok(Some(NangoSettings {
        client: NangoConfig {
            secret_key,
            api_url,
        },
        apps,
    }))
}

/// A host's Composio values, as read from its configuration.
#[derive(Default)]
pub struct ComposioEnvValues {
    /// `COMPOSIO_API_KEY`: the Composio project's API key.
    pub api_key: Option<String>,
}

/// Composio's settings, or `None` without an API key (no Composio). The
/// apps it serves are its project's enabled auth configs, read from
/// Composio, so there is nothing else to configure.
pub fn composio_settings(values: ComposioEnvValues) -> anyhow::Result<Option<ComposioSettings>> {
    let Some(api_key) = values.api_key.filter(|key| !key.trim().is_empty()) else {
        tracing::info!("Composio key not set; Composio connectors disabled");
        return Ok(None);
    };
    let api_url = url::Url::parse(service_urls::ComposioApiUrl::new()?.as_str())
        .context("the Composio API is not a URL")?;

    Ok(Some(ComposioSettings {
        client: ComposioConfig { api_key, api_url },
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

/// The PostHog project the `connect-v2` rollout flag is read from, or `None`
/// without a project token: nobody is on ConnectV2.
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

maybe_env_var! {
    struct ConnectorEnv {
        /// Macro's OAuth client id at the connector service. Unset: no
        /// connector, and nobody is on ConnectV2 whatever the flag says.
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
        /// Local stacks only: where the browser reaches the connector's
        /// authorize page when it poses as dev's host.
        ConnectorAuthorizeOrigin,
        /// Local stacks only: `true` puts every user on ConnectV2, PostHog
        /// unread.
        ConnectV2LocalRollout,
        /// Local stacks only: `true` puts every user on the `nango` flag,
        /// PostHog unread. Nango still needs `NANGO_SECRET_KEY` and counts
        /// only beside ConnectV2.
        NangoLocalRollout,
        /// Local stacks only: `true` puts every user on the `composio` flag,
        /// PostHog unread. Composio still needs `COMPOSIO_API_KEY` and counts
        /// only beside ConnectV2.
        ComposioLocalRollout,
        /// The KMS keys (ids or ARNs, comma-separated) whose public halves
        /// Macro publishes as the connector's client at
        /// `/connectors/jwks.json`: every key allowed to sign as the client,
        /// each service's current one and any being rotated in or out. Unset:
        /// nothing is published (the route answers 404).
        ConnectorClientJwksKmsKeyIds,
    }
}

/// A set, non-blank value of the connector's environment.
fn connector_value(value: Option<&str>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// The connector service as this host's OAuth client, or `None` without
/// `CONNECTOR_CLIENT_ID` (no connector, and nobody on ConnectV2). The signing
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
        grant_cipher,
        authorize_origin,
    }))
}

/// Whether a local stack puts everyone on ConnectV2
/// (`CONNECT_V2_LOCAL_ROLLOUT=true`). Refused outside local.
pub fn connect_v2_local_rollout(environment: Environment) -> anyhow::Result<bool> {
    let env = ConnectorEnv::new();
    local_switch(
        "CONNECT_V2_LOCAL_ROLLOUT",
        env.connect_v2_local_rollout
            .as_ref()
            .and_then(|value| value.value()),
        environment,
    )
}

/// Whether a local stack puts everyone on the `nango` flag
/// (`NANGO_LOCAL_ROLLOUT=true`). Refused outside local.
pub fn nango_local_rollout(environment: Environment) -> anyhow::Result<bool> {
    let env = ConnectorEnv::new();
    local_switch(
        "NANGO_LOCAL_ROLLOUT",
        env.nango_local_rollout
            .as_ref()
            .and_then(|value| value.value()),
        environment,
    )
}

/// Whether a local stack puts everyone on the `composio` flag
/// (`COMPOSIO_LOCAL_ROLLOUT=true`). Refused outside local.
pub fn composio_local_rollout(environment: Environment) -> anyhow::Result<bool> {
    let env = ConnectorEnv::new();
    local_switch(
        "COMPOSIO_LOCAL_ROLLOUT",
        env.composio_local_rollout
            .as_ref()
            .and_then(|value| value.value()),
        environment,
    )
}

/// A local stack's `true` switch named `name`, refused outside local.
fn local_switch(name: &str, value: Option<&str>, environment: Environment) -> anyhow::Result<bool> {
    let on = connector_value(value).is_some_and(|value| value == "true");
    if on && !matches!(environment, Environment::Local) {
        anyhow::bail!("{name} is for local stacks only");
    }
    Ok(on)
}

/// The public keys to publish as the connector's client
/// (`CONNECTOR_CLIENT_JWKS_KMS_KEY_IDS`), each read from KMS; `None` when
/// unset. A listed key that can't be read fails startup: a partial set
/// would let the connector refuse a key Macro signs with.
pub async fn connector_client_jwks()
-> anyhow::Result<Option<connectors_outbound::composition::ClientJwks>> {
    let env = ConnectorEnv::new();
    let Some(listed) = connector_value(
        env.connector_client_jwks_kms_key_ids
            .as_ref()
            .and_then(|value| value.value()),
    ) else {
        return Ok(None);
    };
    let key_ids: Vec<String> = listed
        .split(',')
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    let jwks = connectors_outbound::composition::client_jwks_from_kms(&key_ids)
        .await
        .map_err(|error| {
            anyhow::anyhow!(
                "CONNECTOR_CLIENT_JWKS_KMS_KEY_IDS names a key that can't be published: {error:?}"
            )
        })?;
    Ok(Some(jwks))
}
