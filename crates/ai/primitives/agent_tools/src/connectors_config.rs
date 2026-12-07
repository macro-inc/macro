//! What a host builds its one [`connectors_outbound::composition::Connectors`]
//! from: [`connectors_config_from_env`] for hosts that read the shared
//! AI-tools environment, and the pieces every host's configuration shares.

use anyhow::Context;
use macro_env::Environment;
use macro_env_var::maybe_env_var;
use secretsmanager_client::{SecretManager, SecretsManager};
use {
    connectors_outbound::composition::AesKey,
    connectors_outbound::composition::ConnectorServiceConfig,
    connectors_outbound::composition::ConnectorTokenSigning,
    connectors_outbound::composition::ConnectorsConfig,
    connectors_outbound::composition::FeatureFlagsConfig,
    connectors_outbound::composition::OAuthClientMetadata,
    connectors_outbound::composition::PreRegisteredProviders,
};

#[cfg(test)]
mod test;

maybe_env_var! {
    struct ConnectorsEnv {
        /// Secrets Manager name (or local value) of the key native MCP
        /// servers' credentials are encrypted with.
        McpCredentialsKeySecretName,
        /// PostHog project token.
        PosthogApiKey,
        /// Regional PostHog origin; defaults to the US origin.
        PosthogHost,
        /// The bare id of the KMS key connector tokens are signed with
        /// (hosted environments).
        ConnectorTokenKmsKeyId,
        /// The id of the local key connector tokens are signed with.
        ConnectorTokenSigningKid,
        /// The key connector tokens are signed with, a PKCS#8 PEM.
        ConnectorTokenSigningKey,
        /// The issuer stamped into minted tokens.
        MacroApiTokenIssuer,
        /// The audience stamped into minted tokens, in place of the
        /// environment's own: a local stack calling a deployed connector
        /// service. Refused outside `ENVIRONMENT=local`.
        ConnectorTokenAudience,
        /// The origin hosted flows end at in place of the app's: a local
        /// stack's recorder. Refused outside `ENVIRONMENT=local`.
        ConnectorCallbackOrigin,
        /// `true` turns the connector service's rollout on for everyone on
        /// a local stack, which has no PostHog project to read it from.
        ConnectorServiceLocalRollout,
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
    let aws = macro_aws_config::get_macro_aws_config().await;
    let secrets = SecretsManager::new(aws_sdk_secretsmanager::Client::new(&aws));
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
        feature_flags: feature_flags_config(
            value!(posthog_api_key).as_deref(),
            value!(posthog_host).as_deref(),
        ),
        connector_service: connector_service_config(
            ConnectorTokenKeys {
                kms_key_id: value!(connector_token_kms_key_id),
                signing_kid: value!(connector_token_signing_kid),
                signing_key: value!(connector_token_signing_key),
            },
            value!(macro_api_token_issuer),
            connector_token_audience(environment, value!(connector_token_audience).as_deref())?,
            connector_callback_origin(environment, value!(connector_callback_origin).as_deref())?,
            &aws,
        )?,
        connector_service_local_rollout: connector_service_local_rollout(
            value!(connector_service_local_rollout).as_deref(),
        )?,
    }))
}

/// `CONNECTOR_SERVICE_LOCAL_ROLLOUT`: `true` turns the connector service's
/// rollout on for everyone, unset or `false` leaves it to the flag. The
/// composition refuses `true` outside `ENVIRONMENT=local`.
pub fn connector_service_local_rollout(value: Option<&str>) -> anyhow::Result<bool> {
    value.map_or(Ok(false), |value| {
        value
            .trim()
            .parse()
            .context("CONNECTOR_SERVICE_LOCAL_ROLLOUT must be `true` or `false`")
    })
}

/// The audience of the connector tokens a process mints: the connector
/// deployment of `environment`, or with `CONNECTOR_TOKEN_AUDIENCE` set
/// (`value`) that one, so a local stack can call a deployed connector
/// service. Outside `ENVIRONMENT=local` only the environment's own audience
/// is accepted (as the connectors composition does); blank is unset.
pub fn connector_token_audience(
    environment: Environment,
    value: Option<&str>,
) -> anyhow::Result<String> {
    let derived = connectors_outbound::composition::connector_token_audience(environment);
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(derived.to_owned()),
        Some(audience) if matches!(environment, Environment::Local) || audience == derived => {
            Ok(audience.to_owned())
        }
        Some(_) => {
            anyhow::bail!("CONNECTOR_TOKEN_AUDIENCE is for local stacks only, not {environment}")
        }
    }
}

/// Where the connector service's hosted flows end instead of the app
/// origin: with `CONNECTOR_CALLBACK_ORIGIN` set (`value`), that origin, so a
/// local stack can send a flow's end to a recorder and replay it in a
/// signed-in browser. An `https` origin, or `http` on `localhost` or
/// `127.0.0.1`. Refused outside `ENVIRONMENT=local`; blank is unset.
pub fn connector_callback_origin(
    environment: Environment,
    value: Option<&str>,
) -> anyhow::Result<Option<url::Url>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    anyhow::ensure!(
        matches!(environment, Environment::Local),
        "CONNECTOR_CALLBACK_ORIGIN is for local stacks only, not {environment}"
    );
    let origin = url::Url::parse(value).context("CONNECTOR_CALLBACK_ORIGIN is not a URL")?;
    let loopback = matches!(origin.host_str(), Some("localhost" | "127.0.0.1"));
    anyhow::ensure!(
        origin.scheme() == "https" || (origin.scheme() == "http" && loopback),
        "CONNECTOR_CALLBACK_ORIGIN must be https, or http on localhost or 127.0.0.1"
    );
    anyhow::ensure!(
        origin.path() == "/" && origin.query().is_none() && origin.fragment().is_none(),
        "CONNECTOR_CALLBACK_ORIGIN must be an origin, with no path"
    );
    Ok(Some(origin))
}

/// The connector token signing key settings a process read.
#[derive(Debug, Default)]
pub struct ConnectorTokenKeys {
    /// `CONNECTOR_TOKEN_KMS_KEY_ID`: the bare id of a KMS key.
    pub kms_key_id: Option<String>,
    /// `CONNECTOR_TOKEN_SIGNING_KID`: a local key's id.
    pub signing_kid: Option<String>,
    /// `CONNECTOR_TOKEN_SIGNING_KEY`: a local key, a PKCS#8 PEM.
    pub signing_key: Option<String>,
}

/// The connector service, when the process holds a connector token signing
/// key, with `MACRO_API_TOKEN_ISSUER` as the tokens' issuer and `audience`
/// ([`connector_token_audience`]) as their audience, hosted flows ending at
/// `callback_origin` ([`connector_callback_origin`]) when set:
/// `CONNECTOR_TOKEN_KMS_KEY_ID` signs with that KMS key (reached with
/// `aws`), `CONNECTOR_TOKEN_SIGNING_KID` and `CONNECTOR_TOKEN_SIGNING_KEY`
/// together with a local key. Without a key there are no hosted
/// connections; both kinds of key, half a local key or a key without an
/// issuer is a configuration error.
pub fn connector_service_config(
    keys: ConnectorTokenKeys,
    issuer: Option<String>,
    audience: String,
    callback_origin: Option<url::Url>,
    aws: &macro_aws_config::SdkConfig,
) -> anyhow::Result<Option<ConnectorServiceConfig>> {
    let blank = |value: Option<String>| value.filter(|value| !value.trim().is_empty());
    let (kms_key_id, signing_kid, signing_key, issuer) = (
        blank(keys.kms_key_id),
        blank(keys.signing_kid),
        blank(keys.signing_key),
        blank(issuer),
    );
    let signing = match (kms_key_id, signing_kid, signing_key) {
        (None, None, None) => return Ok(None),
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => anyhow::bail!(
            "set either CONNECTOR_TOKEN_KMS_KEY_ID or CONNECTOR_TOKEN_SIGNING_KID and CONNECTOR_TOKEN_SIGNING_KEY, not both"
        ),
        (Some(key_id), None, None) => ConnectorTokenSigning::Kms {
            key_id,
            aws: Box::new(aws.clone()),
        },
        (None, Some(kid), Some(key)) => ConnectorTokenSigning::Pem { kid, key },
        (None, _, _) => anyhow::bail!(
            "CONNECTOR_TOKEN_SIGNING_KID and CONNECTOR_TOKEN_SIGNING_KEY must be set together"
        ),
    };
    let Some(issuer) = issuer else {
        anyhow::bail!("MACRO_API_TOKEN_ISSUER must be set with a connector token signing key");
    };
    Ok(Some(ConnectorServiceConfig {
        signing,
        issuer,
        audience,
        callback_origin,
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

/// The PostHog project the rollout flag is read from, or `None` without a
/// project token: nobody is on the connector service.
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
