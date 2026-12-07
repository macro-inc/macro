//! The one place the crate's adapters are built: [`build`] turns a process's
//! configuration into [`Connectors`] over every source, the overlay table and
//! the rollout flag, and [`compose`] also into what the routes need beside
//! them: the app catalog and the server sign-ins the OAuth callback finishes.
//!
//! Call one of them once per process, at startup: the flag's cache, the
//! overlay table's cache live in what it builds.

use crate::app_directory::ServiceAppDirectory;
use crate::connector_connections::ConnectorConnectionsRepo;
use crate::connector_service::events::RepoServiceEvents;
use crate::connector_service::{ClientTokens, ConnectorServiceSettings, ConnectorServiceSource};
use crate::connector_tokens::{kms_connector_tokens, local_connector_tokens};
use crate::github_link::GithubLinkSource;
use crate::github_link::auth_service::AuthServiceGithubLink;
use crate::guarded_http::{AddressPolicy, McpHttp};
use crate::mcp_runtime::RmcpRuntime;
use crate::native::oauth::OAuthService;
use crate::native::pg_server_repo::PgServerRepo;
use crate::native::redis_state_store::RedisOAuthStateStore;
use crate::native::sign_in::OAuthSignIn;
use crate::native::source::NativeSource;
use crate::overlays::PgOverlayCatalog;
use crate::rollout_flag::CachedConnectorServiceFlag;
use authentication_service_client::AuthServiceClient;
use connectors_core::catalog::Overlays;
use connectors_core::discovery::{AppDirectory, Catalog};
use connectors_core::ports::{ConnectorServiceFlagReader, OverlayCatalog, ServerDirectory, Source};
use connectors_core::service_events::ServiceEvents;
use connectors_core::tokens::ConnectorTokens;
use feature_flags_outbound::posthog::PostHogFeatureFlags;
use macro_env::Environment;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

#[cfg(test)]
mod test;

/// The services as this crate composes them: over rmcp sessions.
pub type Connectors = connectors_core::service::Connectors<RmcpRuntime>;
/// Proof that a connection may be dialed for MCP tools, over rmcp sessions.
pub type McpHandle = connectors_core::models::McpHandle<mcp_toolset::McpServer>;
/// Everything one user has, over rmcp sessions.
pub type McpConnections = connectors_core::models::McpConnections<mcp_toolset::McpServer>;
/// Proof that a session's scope allows a destination, over rmcp sessions.
pub type Permitted<'a> = connectors_core::models::Permitted<'a, mcp_toolset::McpServer>;

// The types a process fills [`ConnectorsConfig`] with, named here so the
// composition root never reaches into a source's module.
pub use crate::connector_tokens::connector_token_audience;
pub use crate::native::models::{AesKey, OAuthClientMetadata};
#[cfg(feature = "providers")]
pub use crate::native::provider_registry::PreRegisteredProviders;

/// How long one read of the rollout flag may take before it counts as off.
const FLAG_READ_TIMEOUT: Duration = Duration::from_secs(3);

/// Who the catalog is read as: `GET /providers` names no user of its own,
/// but every call to the connector service carries a connector token. A
/// reserved `example.com` address, no real account, so a dev test key (which
/// verifies only `@example.com` subjects) can read the catalog too.
const CATALOG_READER: &str = "macro|connectors-catalog@example.com";

/// Opening a connection to the connector service for an MCP session.
const SERVICE_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The longest an MCP session to the connector service waits for its next
/// bytes; the session itself has no overall limit.
const SERVICE_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

/// What [`build`] needs from the process's configuration.
pub struct ConnectorsConfig {
    /// Where this process runs: which addresses user servers may resolve
    /// to, and the flag provider's targeting.
    pub environment: Environment,
    /// The web app's origin, where a user links GitHub.
    pub app_origin: Url,
    /// The key native servers' credentials are encrypted with.
    pub mcp_credentials_key: AesKey,
    /// The OAuth client Macro signs in to native servers as.
    pub mcp_oauth_client: OAuthClientMetadata,
    /// Native servers that take Macro's registered client instead of
    /// registering one on the fly.
    #[cfg(feature = "providers")]
    pub mcp_pre_registered: PreRegisteredProviders,
    /// The flag provider, when this process has its key. Without one,
    /// nobody is on the connector service.
    pub feature_flags: Option<FeatureFlagsConfig>,
    /// The connector service, when this process can mint connector tokens.
    /// Without it, nobody has hosted connections.
    pub connector_service: Option<ConnectorServiceConfig>,
    /// Turn the connector service's rollout on for everyone without reading
    /// the flag provider (`CONNECTOR_SERVICE_LOCAL_ROLLOUT`): a local stack
    /// has no PostHog project to read it from. Refused outside
    /// `ENVIRONMENT=local`.
    pub connector_service_local_rollout: bool,
}

/// How this process mints connector tokens for the connector service
/// (`ConnectorServiceUrl`).
#[derive(Debug)]
pub struct ConnectorServiceConfig {
    /// The key the tokens are signed with.
    pub signing: ConnectorTokenSigning,
    /// The tokens' issuer (`MACRO_API_TOKEN_ISSUER`).
    pub issuer: String,
    /// The tokens' audience: [`connector_token_audience`] of the process's
    /// environment, or on a local stack another deployment's
    /// (`CONNECTOR_TOKEN_AUDIENCE`), so it can call that deployment.
    /// Refused outside `ENVIRONMENT=local` unless it is the environment's
    /// own.
    pub audience: String,
    /// Where hosted flows end instead of the app origin: on a local stack, a
    /// recorder whose callback is replayed in a signed-in browser
    /// (`CONNECTOR_CALLBACK_ORIGIN`). Refused outside `ENVIRONMENT=local`.
    pub callback_origin: Option<Url>,
}

/// The key connector tokens are signed with.
pub enum ConnectorTokenSigning {
    /// An asymmetric KMS key (`CONNECTOR_TOKEN_KMS_KEY_ID`): hosted
    /// environments. Its bare key id is the `kid` the service trusts its
    /// public half by; an alias or ARN is refused at startup.
    Kms {
        /// The KMS key id.
        key_id: String,
        /// The AWS configuration KMS is reached with.
        aws: Box<aws_types::SdkConfig>,
    },
    /// A local P-256 key: local stacks and tests.
    Pem {
        /// The key's id, as the service's verifier knows its public half
        /// (`CONNECTOR_TOKEN_SIGNING_KID`).
        kid: String,
        /// The key, a PKCS#8 PEM (`CONNECTOR_TOKEN_SIGNING_KEY`).
        key: String,
    },
}

impl std::fmt::Debug for ConnectorTokenSigning {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kms { key_id, .. } => formatter
                .debug_struct("Kms")
                .field("key_id", key_id)
                .finish_non_exhaustive(),
            Self::Pem { kid, .. } => formatter
                .debug_struct("Pem")
                .field("kid", kid)
                .finish_non_exhaustive(),
        }
    }
}

/// The PostHog project the rollout flag is read from.
pub struct FeatureFlagsConfig {
    /// The project's regional ingestion origin.
    pub host: String,
    /// The project token.
    pub api_key: String,
}

/// The catalog of connectable apps the `/connectors` routes and the
/// discovery tool browse.
pub type ConnectorCatalog = Catalog<Connectors>;

/// Finishing sign-ins to servers added by URL, which the OAuth callback
/// route runs.
pub use connectors_core::sign_in::ServerSignIns;

/// The connection services and what the routes need beside them, over one
/// set of adapters and caches.
pub struct Composed {
    /// The connection services.
    pub connectors: Connectors,
    /// The catalog of connectable apps, with statuses from `connectors`.
    pub catalog: ConnectorCatalog,
    /// Finishing sign-ins to servers by URL, for the OAuth callback route.
    pub sign_ins: ServerSignIns,
    /// Applying the connector service's events, for its events route;
    /// `None` without the service.
    pub service_events: Option<Arc<dyn ServiceEvents>>,
}

/// The connection services over every source this process is configured
/// for.
///
/// Native servers and the GitHub link are always on; the connector service
/// with its configuration.
pub fn build(
    config: ConnectorsConfig,
    pool: PgPool,
    redis: Arc<redis::Client>,
    auth_service: AuthServiceClient,
) -> Result<Connectors, Report> {
    compose(config, pool, redis, auth_service).map(|composed| composed.connectors)
}

/// [`build`], with the catalog and the server sign-ins the routes need.
///
/// The catalog's directory is the connector service's catalog, or empty
/// without the service; overlaid apps and GitHub are connectable all the
/// same.
pub fn compose(
    config: ConnectorsConfig,
    pool: PgPool,
    redis: Arc<redis::Client>,
    auth_service: AuthServiceClient,
) -> Result<Composed, Report> {
    let http =
        McpHttp::new(AddressPolicy::for_environment(config.environment)).map_err(Report::new)?;

    // Native servers, signed in to with Macro's own OAuth client. GitHub's
    // row only keeps the link's toggle and name; the link source owns it.
    let servers = PgServerRepo::new(pool.clone(), config.mcp_credentials_key);
    let oauth = Arc::new(OAuthService::new(
        servers.clone(),
        RedisOAuthStateStore::new(redis),
        config.mcp_oauth_client.clone(),
        http.clone(),
        #[cfg(feature = "providers")]
        config.mcp_pre_registered,
    ));
    let sign_in = OAuthSignIn::new(Arc::clone(&oauth), &config.mcp_oauth_client)?;
    let servers = Arc::new(servers);
    let native = Arc::new(NativeSource::new(Arc::clone(&servers), oauth, http.clone()));
    let github = GithubLinkSource::new(
        Arc::new(AuthServiceGithubLink::new(auth_service)),
        servers,
        http,
        &config.app_origin,
    )?;

    let mut sources: Vec<Arc<dyn Source<McpServer>>> = vec![native.clone(), Arc::new(github)];

    let flags = config
        .feature_flags
        .map(|flags| {
            PostHogFeatureFlags::new(
                &flags.host,
                flags.api_key,
                FLAG_READ_TIMEOUT,
                config.environment,
            )
        })
        .transpose()?;

    if config.connector_service_local_rollout && !matches!(config.environment, Environment::Local) {
        return Err(rootcause::report!(
            "CONNECTOR_SERVICE_LOCAL_ROLLOUT is for local stacks only, not {}",
            config.environment
        ));
    }
    let flag = SharedFlag(Arc::new(
        CachedConnectorServiceFlag::new(flags)
            .with_local_rollout(config.connector_service_local_rollout),
    ));
    let overlays = SharedOverlays(Arc::new(PgOverlayCatalog::new(pool.clone())));

    let (directory, service_events): (Arc<dyn AppDirectory>, Option<Arc<dyn ServiceEvents>>) =
        match config.connector_service {
            Some(service) => {
                if service.audience != connector_token_audience(config.environment)
                    && !matches!(config.environment, Environment::Local)
                {
                    return Err(rootcause::report!(
                        "CONNECTOR_TOKEN_AUDIENCE is for local stacks only, not {}",
                        config.environment
                    ));
                }
                if service.callback_origin.is_some()
                    && !matches!(config.environment, Environment::Local)
                {
                    return Err(rootcause::report!(
                        "CONNECTOR_CALLBACK_ORIGIN is for local stacks only, not {}",
                        config.environment
                    ));
                }
                let pool_for_events = pool.clone();
                let source = connector_service_source(service, &config.app_origin, pool)?;
                let catalog = source.catalog();
                sources.push(Arc::new(source));
                (
                    Arc::new(ServiceAppDirectory::new(
                        catalog.clone(),
                        flag.clone(),
                        overlays.clone(),
                    )),
                    Some(Arc::new(RepoServiceEvents::new(
                        ConnectorConnectionsRepo::new(pool_for_events),
                        catalog,
                    ))),
                )
            }
            None => (
                Arc::new(ServiceAppDirectory::without_service(
                    flag.clone(),
                    overlays.clone(),
                )),
                None,
            ),
        };

    let connectors = Connectors::new(
        sources,
        Some(native as Arc<dyn ServerDirectory<McpServer>>),
        flag,
        overlays.clone(),
    );

    Ok(Composed {
        catalog: Catalog::new(directory, connectors.clone()),
        sign_ins: ServerSignIns::new(Arc::new(sign_in), overlays),
        service_events,
        connectors,
    })
}

/// The connector service as a source: tokens signed with the configured
/// key, the service at `ConnectorServiceUrl`, hosted flows ending at
/// `app_origin` or the configured callback origin.
fn connector_service_source(
    config: ConnectorServiceConfig,
    app_origin: &Url,
    pool: PgPool,
) -> Result<ConnectorServiceSource, Report> {
    let tokens = connector_service_tokens(&config)?;
    let service_url = Url::parse(service_urls::ConnectorServiceUrl::new()?.as_ref())?;
    let catalog_reader = MacroUserIdStr::parse_from_str(CATALOG_READER)
        .map_err(|error| rootcause::report!("{error}"))?
        .into_owned();
    let client = connector_client::ConnectorClient::new(
        service_url.clone(),
        Arc::new(ClientTokens(tokens.clone())),
    )
    .map_err(Report::new)?
    .with_providers_caller(catalog_reader);
    let mcp_http = reqwest::Client::builder()
        .connect_timeout(SERVICE_CONNECT_TIMEOUT)
        .read_timeout(SERVICE_IDLE_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(Report::new)?;

    Ok(ConnectorServiceSource::new(
        Arc::new(client),
        tokens,
        ConnectorConnectionsRepo::new(pool),
        ConnectorServiceSettings {
            service_url,
            app_origin: app_origin.clone(),
            callback_origin: config.callback_origin,
        },
        mcp_http,
    ))
}

/// Connector tokens from the configured issuer for the configured
/// audience, signed with the configured key.
fn connector_service_tokens(
    config: &ConnectorServiceConfig,
) -> Result<Arc<dyn ConnectorTokens>, Report> {
    let (issuer, audience) = (config.issuer.as_str(), config.audience.as_str());
    Ok(match &config.signing {
        ConnectorTokenSigning::Kms { key_id, aws } => {
            Arc::new(kms_connector_tokens(aws, key_id, issuer, audience)?)
        }
        ConnectorTokenSigning::Pem { kid, key } => {
            Arc::new(local_connector_tokens(kid, key, issuer, audience)?)
        }
    })
}

/// One rollout flag and its cache, read by the services and the directory.
struct SharedFlag<F>(Arc<CachedConnectorServiceFlag<F>>);

impl<F> Clone for SharedFlag<F> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<F: feature_flags_core::FeatureFlags + 'static> ConnectorServiceFlagReader for SharedFlag<F> {
    async fn read(&self, user: &MacroUserIdStr<'static>) -> Result<bool, Report> {
        self.0.read(user).await
    }
}

/// One overlay table and its cache, read by the services and the sign-ins.
#[derive(Clone)]
struct SharedOverlays(Arc<PgOverlayCatalog>);

impl OverlayCatalog for SharedOverlays {
    async fn overlays(&self) -> Result<Overlays, Report> {
        self.0.overlays().await
    }
}
