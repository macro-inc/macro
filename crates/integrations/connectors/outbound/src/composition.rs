//! The one place the crate's adapters are built: [`build`] turns a process's
//! configuration into [`Connectors`] over every source and the overlay
//! table, and [`compose`] also into what the routes need beside
//! them: the app catalog and the server sign-ins the OAuth callback finishes.
//!
//! Call one of them once per process, at startup: the overlay table's cache
//! lives in what it builds.

use crate::app_directory::HostedAppDirectory;
use crate::app_directory::merged::MergedAppDirectory;
use crate::app_directory::native::{NativeAppDirectory, ShippedMetadata};
use crate::github_link::GithubLinkSource;
use crate::github_link::auth_service::AuthServiceGithubLink;
use crate::guarded_http::{AddressPolicy, McpHttp};
use crate::hosted_connections::{HostedRepo, Provider};
use crate::mcp_runtime::RmcpRuntime;
use crate::native::oauth::OAuthService;
use crate::native::pg_server_repo::PgServerRepo;
use crate::native::redis_state_store::RedisOAuthStateStore;
use crate::native::sign_in::OAuthSignIn;
use crate::native::source::NativeSource;
use crate::overlays::PgOverlayCatalog;
use crate::pipedream::api::PipedreamClient;
use crate::pipedream::source::PipedreamSource;
use authentication_service_client::AuthServiceClient;
use connectors_core::catalog::Overlays;
use connectors_core::discovery::{AppDirectory, Catalog};
use connectors_core::ports::{OverlayCatalog, ServerDirectory, Source};
use macro_env::Environment;
use mcp_toolset::McpServer;
use rootcause::Report;
use rootcause::compat::IntoRootcause as _;
use sqlx::PgPool;
use std::sync::Arc;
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
pub use crate::native::models::{AesKey, OAuthClientMetadata};
#[cfg(feature = "providers")]
pub use crate::native::provider_registry::PreRegisteredProviders;
pub use crate::pipedream::api::{
    DEFAULT_API_URL as PIPEDREAM_DEFAULT_API_URL, DEFAULT_MCP_URL as PIPEDREAM_DEFAULT_MCP_URL,
    PipedreamConfig,
};

/// What [`build`] needs from the process's configuration.
pub struct ConnectorsConfig {
    /// Where this process runs: which addresses user servers may resolve
    /// to.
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
    /// Pipedream, when this process has its credentials.
    pub pipedream: Option<PipedreamSettings>,
}

/// Pipedream's client settings, and where it reports connect-flow outcomes.
pub struct PipedreamSettings {
    /// The client.
    pub client: PipedreamConfig,
    /// The webhook Pipedream posts connect-flow outcomes to, when this
    /// process serves one.
    pub webhook_uri: Option<String>,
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
}

/// The connection services over every source this process is configured
/// for.
///
/// Native servers and the GitHub link are always on; Pipedream only with
/// its credentials.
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
/// The catalog lists every app a native source connects (the overlay
/// table and GitHub), with the
/// metadata shipped in `app_directory/native_apps.json`. With Pipedream it is
/// Pipedream's directory with those apps' native entries in place, and the
/// native catalog alone while Pipedream's directory is down.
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

    let pipedream = match config.pipedream {
        Some(settings) => {
            let client = PipedreamClient::new(settings.client).into_rootcause()?;
            let client = match settings.webhook_uri {
                Some(uri) => client.with_webhook_uri(uri),
                None => client,
            };
            Some(Arc::new(client))
        }
        None => None,
    };
    let mut sources: Vec<Arc<dyn Source<McpServer>>> = vec![native.clone(), Arc::new(github)];
    if let Some(client) = &pipedream {
        sources.push(Arc::new(PipedreamSource::new(
            client.clone(),
            HostedRepo::new(pool.clone(), Provider::Pipedream),
        )));
    }
    let overlays = SharedOverlays(Arc::new(PgOverlayCatalog::new(pool)));
    let native_directory =
        NativeAppDirectory::new(overlays.clone(), Arc::new(ShippedMetadata::load()?));
    let directory: Arc<dyn AppDirectory> = match &pipedream {
        Some(client) => Arc::new(MergedAppDirectory::new(
            native_directory,
            HostedAppDirectory::new(client.clone()),
        )),
        None => Arc::new(native_directory),
    };

    let connectors = Connectors::new(
        sources,
        Some(native as Arc<dyn ServerDirectory<McpServer>>),
        overlays.clone(),
    );

    Ok(Composed {
        catalog: Catalog::new(directory, connectors.clone()),
        sign_ins: ServerSignIns::new(Arc::new(sign_in), overlays),
        connectors,
    })
}

/// One overlay table and its cache, read by the services and the sign-ins.
#[derive(Clone)]
struct SharedOverlays(Arc<PgOverlayCatalog>);

impl OverlayCatalog for SharedOverlays {
    async fn overlays(&self) -> Result<Overlays, Report> {
        self.0.overlays().await
    }
}
