//! What [`compose`](crate::composition::compose) is built from:
//! [`CatalogConfig::from_env`], read once at startup from the process's
//! environment (Doppler's `APP_SECRETS_JSON` in ECS), through the
//! `macro_env_var` macros. A source with no credentials here is not built;
//! whether a built source serves anything is the catalog tables' answer, never
//! configuration.

use integrations_outbound::mcp_servers::models::{AesKey, OAuthClientMetadata};
use integrations_outbound::mcp_servers::provider_registry::PreRegisteredProviders;
use macro_env::Environment;
use rootcause::Report;
use secretsmanager_client::{SecretManager, SecretsManager};
use source_composio::ComposioConfig;
use source_macro_connect::signing::SigningKey;
use source_macro_connect::{ClientJwks, ConnectorConfig};
use source_nango::NangoConfig;
use url::Url;

#[cfg(test)]
mod test;

/// Everything the catalog's sources are built from. Read it with
/// [`CatalogConfig::from_env`] (or [`CatalogConfig::from_reader_env`]); a
/// test builds one with [`CatalogConfig::without_sources`].
pub struct CatalogConfig {
    /// Where this process runs: which addresses user servers may resolve
    /// to.
    pub(crate) environment: Environment,
    /// The web app's origin, where a user links GitHub and where the
    /// connector's callback lands.
    pub(crate) app_origin: Url,
    /// The key servers' credentials are encrypted with.
    pub(crate) mcp_credentials_key: AesKey,
    /// The OAuth client Macro signs in to servers as.
    pub(crate) mcp_oauth_client: OAuthClientMetadata,
    /// Servers that take Macro's registered client instead of registering
    /// one on the fly.
    pub(crate) mcp_pre_registered: PreRegisteredProviders,
    /// Nango Cloud, when this process has its secret key.
    pub(crate) nango: Option<NangoConfig>,
    /// Composio, when this process has its API key.
    pub(crate) composio: Option<ComposioConfig>,
    /// The connector service (Macro Connect), when this process is one of its
    /// OAuth clients (`CONNECTOR_CLIENT_ID`).
    pub(crate) connector: Option<ConnectorConfig>,
    /// The public keys this process publishes as the connector's client
    /// (`GET /connectors/jwks.json`); `None` publishes nothing (404).
    pub(crate) client_jwks: Option<ClientJwks>,
}

/// The key servers' credentials are encrypted with: 32 bytes.
#[derive(Clone)]
pub struct CredentialsKey(AesKey);

impl CredentialsKey {
    /// The key from its base64 form, as Secrets Manager holds it.
    pub fn from_base64(value: &str) -> Result<Self, Report> {
        AesKey::try_from(value).map(Self).map_err(report)
    }

    /// The key from its raw bytes.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, Report> {
        AesKey::try_from(bytes).map(Self).map_err(report)
    }

    /// The raw key bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        self.0.as_bytes()
    }
}

/// Which process reads the configuration: they differ in what they serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// The agent harness: serves the connect flows and the connector's
    /// routes, so it needs every pre-registered client and publishes the
    /// client keys.
    AgentHarness,
    /// A process that only reads connections (document storage): no
    /// connect flow, no published keys.
    Reader,
}

/// The variables the catalog reads (the macro writes their accessors).
#[allow(missing_docs)]
mod env {
    use macro_env_var::maybe_env_var;

    maybe_env_var! {
        pub struct CatalogEnv {
            /// Secrets Manager name (or local value) of the key servers'
            /// credentials are encrypted with.
            pub McpCredentialsKeySecretName,
            /// The Nango environment's secret API key. Unset: no Nango.
            pub NangoSecretKey,
            /// The Composio project's API key. Unset: no Composio.
            pub ComposioApiKey,
            /// Macro's OAuth client id at the connector service. Unset: no
            /// connector.
            pub ConnectorClientId,
            /// The KMS key (id or ARN; ECC_NIST_P256, SIGN_VERIFY) Macro signs
            /// its client assertions and DPoP proofs with.
            pub ConnectorSigningKmsKeyId,
            /// Local stacks: the `kid` of `CONNECTOR_SIGNING_KEY`.
            pub ConnectorSigningKid,
            /// Local stacks: a P-256 PKCS#8 PEM to sign with in place of KMS.
            pub ConnectorSigningKey,
            /// The KMS key that seals each grant's refresh token.
            pub ConnectorGrantKmsKeyId,
            /// Local stacks only: where the browser reaches the connector's
            /// authorize page when it poses as dev's host.
            pub ConnectorAuthorizeOrigin,
            /// The KMS keys (ids or ARNs, comma-separated) whose public halves
            /// Macro publishes as the connector's client at
            /// `/connectors/jwks.json`. Unset: nothing is published.
            pub ConnectorClientJwksKmsKeyIds,
        }
    }
}
use env::CatalogEnv;

/// `error` as a report.
fn report<E: std::error::Error + Send + Sync + 'static>(error: E) -> Report {
    Report::new(error).into_dynamic()
}

/// A set, non-blank value.
fn set(value: Option<&str>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

impl CatalogConfig {
    /// The configuration of a process whose MCP credentials key is already
    /// resolved (the agent harness reads it through its own `MacroConfig`).
    pub async fn from_env(
        environment: Environment,
        mcp_credentials_key: CredentialsKey,
        host: Host,
    ) -> Result<Self, Report> {
        let CredentialsKey(mcp_credentials_key) = mcp_credentials_key;
        let env = CatalogEnv::new();
        macro_rules! value {
            ($field:ident) => {
                set(env.$field.as_ref().and_then(|value| value.value()))
            };
        }
        let app_origin = app_origin()?;
        Ok(Self {
            environment,
            mcp_oauth_client: mcp_oauth_client()?,
            mcp_credentials_key,
            mcp_pre_registered: pre_registered_providers(host)?,
            nango: nango(value!(nango_secret_key))?,
            composio: composio(value!(composio_api_key))?,
            connector: connector(environment, &env, &app_origin).await?,
            client_jwks: match host {
                Host::AgentHarness => {
                    client_jwks(value!(connector_client_jwks_kms_key_ids)).await?
                }
                Host::Reader => None,
            },
            app_origin,
        })
    }

    /// The configuration of a reading process that resolves the MCP
    /// credentials key itself (`MCP_CREDENTIALS_KEY_SECRET_NAME`), or `None`
    /// where it is unset: that process has no connectors.
    pub async fn from_reader_env(environment: Environment) -> Result<Option<Self>, Report> {
        let env = CatalogEnv::new();
        let Some(secret_name) = set(env
            .mcp_credentials_key_secret_name
            .as_ref()
            .and_then(|value| value.value()))
        else {
            tracing::warn!("MCP_CREDENTIALS_KEY_SECRET_NAME is unset: this host has no connectors");
            return Ok(None);
        };
        let secrets = SecretsManager::new(aws_sdk_secretsmanager::Client::new(
            &macro_aws_config::get_macro_aws_config().await,
        ));
        let key = secrets
            .get_maybe_secret_value(environment, secret_name.as_str())
            .await
            .map_err(|error| {
                rootcause::report!("failed to load the MCP credentials key: {error:?}")
            })?;
        let key = CredentialsKey::from_base64(key.as_ref())
            .map_err(|error| rootcause::report!("invalid MCP credentials key: {error:?}"))?;
        Self::from_env(environment, key, Host::Reader)
            .await
            .map(Some)
    }

    /// A configuration with no hosted source (no connector, Nango or
    /// Composio) and no pre-registered OAuth client: every user holds only
    /// Macro's own and their own servers. Macro signs in to servers as the
    /// client whose metadata document is `client_metadata_url`, returning to
    /// `callback_url`.
    pub fn without_sources(
        environment: Environment,
        app_origin: Url,
        mcp_credentials_key: CredentialsKey,
        client_metadata_url: String,
        callback_url: String,
    ) -> Self {
        Self {
            environment,
            app_origin,
            mcp_credentials_key: mcp_credentials_key.0,
            mcp_oauth_client: OAuthClientMetadata::new(client_metadata_url, callback_url),
            mcp_pre_registered: PreRegisteredProviders::empty(),
            nango: None,
            composio: None,
            connector: None,
            client_jwks: None,
        }
    }
}

/// The web app's origin.
fn app_origin() -> Result<Url, Report> {
    let origin = service_urls::AppServiceUrl::new().map_err(report)?;
    Url::parse(origin.as_str()).map_err(report)
}

/// The OAuth client Macro signs in to users' MCP servers as: its metadata
/// document and callback are served by cognition's public origin.
fn mcp_oauth_client() -> Result<OAuthClientMetadata, Report> {
    let public_url = service_urls::CognitionPublicUrl::new().map_err(report)?;
    let public_url = public_url.as_str().trim_end_matches('/');
    Ok(OAuthClientMetadata::new(
        format!("{public_url}/mcp/servers/auth/client-metadata"),
        format!("{public_url}/mcp/servers/auth/callback"),
    ))
}

/// The servers Macro holds a registered OAuth client for. The agent harness
/// signs in with them and fails without them; a reader signs in to none.
fn pre_registered_providers(host: Host) -> Result<PreRegisteredProviders, Report> {
    match host {
        Host::AgentHarness => PreRegisteredProviders::from_env().map_err(report),
        Host::Reader => Ok(PreRegisteredProviders::from_env().unwrap_or_else(|error| {
            tracing::info!(error = ?error, "pre-registered MCP providers are not configured on this host");
            PreRegisteredProviders::empty()
        })),
    }
}

/// Nango, or `None` without a secret key.
fn nango(secret_key: Option<String>) -> Result<Option<NangoConfig>, Report> {
    let Some(secret_key) = secret_key else {
        tracing::info!("NANGO_SECRET_KEY is unset: no Nango source");
        return Ok(None);
    };
    let api_url =
        Url::parse(service_urls::NangoApiUrl::new().map_err(report)?.as_str()).map_err(report)?;
    Ok(Some(NangoConfig {
        secret_key,
        api_url,
    }))
}

/// Composio, or `None` without an API key.
fn composio(api_key: Option<String>) -> Result<Option<ComposioConfig>, Report> {
    let Some(api_key) = api_key else {
        tracing::info!("COMPOSIO_API_KEY is unset: no Composio source");
        return Ok(None);
    };
    let api_url = Url::parse(
        service_urls::ComposioApiUrl::new()
            .map_err(report)?
            .as_str(),
    )
    .map_err(report)?;
    Ok(Some(ComposioConfig { api_key, api_url }))
}

/// How the connector's client signs, from its environment: the KMS key, or
/// on a local stack a PEM under a `kid`.
fn signing_key(
    environment: Environment,
    kms_key_id: Option<String>,
    kid: Option<String>,
    pem: Option<String>,
) -> Result<SigningKey, Report> {
    match (kms_key_id, kid, pem) {
        (Some(key_id), _, _) => Ok(SigningKey::Kms { key_id }),
        (None, Some(kid), Some(pem)) if matches!(environment, Environment::Local) => {
            Ok(SigningKey::Pem {
                kid,
                pem: pem.replace("\\n", "\n"),
            })
        }
        _ => Err(rootcause::report!(
            "CONNECTOR_CLIENT_ID is set but no signing key is: set CONNECTOR_SIGNING_KMS_KEY_ID \
             (or, on a local stack, CONNECTOR_SIGNING_KID and CONNECTOR_SIGNING_KEY)"
        )),
    }
}

/// The connector service as this process's OAuth client, or `None` without
/// `CONNECTOR_CLIENT_ID`.
async fn connector(
    environment: Environment,
    env: &CatalogEnv,
    app_origin: &Url,
) -> Result<Option<ConnectorConfig>, Report> {
    macro_rules! value {
        ($field:ident) => {
            set(env.$field.as_ref().and_then(|value| value.value()))
        };
    }
    let Some(client_id) = value!(connector_client_id) else {
        return Ok(None);
    };
    let key = signing_key(
        environment,
        value!(connector_signing_kms_key_id),
        value!(connector_signing_kid),
        value!(connector_signing_key),
    )?;
    let signer = source_macro_connect::signing::signer(key)
        .await
        .map_err(|error| rootcause::report!("the connector signing key is unusable: {error:?}"))?;
    let Some(grant_key) = value!(connector_grant_kms_key_id) else {
        return Err(rootcause::report!(
            "CONNECTOR_CLIENT_ID is set but CONNECTOR_GRANT_KMS_KEY_ID is not"
        ));
    };
    let grant_cipher = source_macro_connect::grant_cipher(grant_key)
        .await
        .map_err(|error| rootcause::report!("the connector grant key is unusable: {error:?}"))?;
    let authorize_origin = value!(connector_authorize_origin)
        .filter(|_| matches!(environment, Environment::Local))
        .map(|origin| Url::parse(&origin))
        .transpose()
        .map_err(|error| rootcause::report!("CONNECTOR_AUTHORIZE_ORIGIN is not a URL: {error}"))?;
    let issuer = Url::parse(
        service_urls::ConnectorIssuerUrl::new()
            .map_err(report)?
            .as_str(),
    )
    .map_err(report)?;
    let api_url = Url::parse(
        service_urls::ConnectorApiUrl::new()
            .map_err(report)?
            .as_str(),
    )
    .map_err(report)?;
    let redirect_uri = source_macro_connect::redirect_uri(app_origin).map_err(report)?;
    Ok(Some(ConnectorConfig {
        issuer,
        api_url,
        client_id,
        signer,
        redirect_uri,
        grant_cipher,
        authorize_origin,
    }))
}

/// The key ids a comma-separated list names.
fn key_ids(listed: &str) -> Vec<String> {
    listed
        .split(',')
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect()
}

/// The public keys to publish as the connector's client, each read from KMS;
/// `None` when unset. A listed key that can't be read fails startup: a
/// partial set would let the connector refuse a key Macro signs with.
async fn client_jwks(listed: Option<String>) -> Result<Option<ClientJwks>, Report> {
    let Some(listed) = listed else {
        return Ok(None);
    };
    let jwks = source_macro_connect::client_jwks::client_jwks_from_kms(&key_ids(&listed))
        .await
        .map_err(|error| {
            rootcause::report!(
                "CONNECTOR_CLIENT_JWKS_KMS_KEY_IDS names a key that can't be published: {error:?}"
            )
        })?;
    Ok(Some(jwks))
}
