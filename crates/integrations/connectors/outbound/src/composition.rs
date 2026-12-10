//! The one place the crate's adapters are built: [`build`] turns a process's
//! configuration into [`Connectors`] over every source, the overlay table and
//! the ConnectV2 rollout flag, and [`compose`] also into what the routes need
//! beside them: the app catalog, the server sign-ins the OAuth callback
//! finishes and the connector's pushed events.
//!
//! Call one of them once per process, at startup: the flag's cache, the
//! overlay table's cache and the connector's catalog cache live in what it
//! builds.

use crate::app_directory::HostedAppDirectory;
use crate::app_directory::connector::{
    ConnectorAppCatalog as ConnectorAppCatalogPort, ConnectorAppDirectory, FlaggedAppDirectory,
    OnDirectories,
};
use crate::app_directory::merged::MergedAppDirectory;
use crate::app_directory::native::{NativeAppDirectory, ShippedMetadata};
use crate::app_directory::offline::OfflineAppDirectory;
use crate::app_directory::switched::SwitchedAppDirectory;
use crate::composio::api::ComposioClient;
use crate::composio::apps::{ComposioAppCatalog, SharedComposioApps};
use crate::composio::links::RedisLinks;
use crate::composio::repo::ComposioRepo;
use crate::composio::source::{ComposioSource, ComposioVendor};
use crate::connect_v2_flag::CachedRolloutFlags;
use crate::connector::{
    ConnectorAccess, ConnectorCatalog as ConnectorAppCatalog, ConnectorEvents, ConnectorLoginCheck,
    ConnectorSource, GrantsRepo, RedisFlows, VendorRedirects,
};
use crate::connector_connections::ConnectionsRepo;
use crate::github_link::GithubLinkSource;
use crate::github_link::auth_service::AuthServiceGithubLink;
use crate::guarded_http::{AddressPolicy, McpHttp};
use crate::hosted_apps::{Above, AppsAbove, ConnectorApps, MacroAppIds};
use crate::hosted_connections::{HostedRepo, Provider};
use crate::mcp_runtime::RmcpRuntime;
use crate::nango::api::NangoClient;
use crate::nango::apps::{NangoAppCatalog, SharedNangoApps};
use crate::nango::repo::NangoRepo;
use crate::nango::source::{NangoSource, NangoVendor};
use crate::native::oauth::OAuthService;
use crate::native::pg_server_repo::PgServerRepo;
use crate::native::redis_state_store::RedisOAuthStateStore;
use crate::native::sign_in::OAuthSignIn;
use crate::native::source::NativeSource;
use crate::overlays::PgOverlayCatalog;
use crate::pipedream::api::PipedreamClient;
use crate::pipedream::source::PipedreamSource;
use crate::pipedream_outage_flag::{CachedPipedreamOutageFlag, PipedreamOutage};
use authentication_service_rpc::{AccountLinks, ProviderTokens};
use connectors_core::catalog::{HostedApps, Overlays};
use connectors_core::discovery::{AppDirectory, Catalog};
use connectors_core::models::Provider as ConnectionProvider;
use connectors_core::ports::{
    HostedAppsReader, OverlayCatalog, RolloutFlagReader, RolloutFlags, ServerDirectory, Source,
    SourceKind,
};
use feature_flags_outbound::posthog::PostHogFeatureFlags;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::McpServer;
use rootcause::Report;
use rootcause::compat::IntoRootcause as _;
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
pub use crate::composio::ComposioConfig;
pub use crate::connector::ConnectorConfig;
pub use crate::connector::client_jwks::{PublicKeys, client_jwks, client_jwks_from_kms};
pub use crate::connector::signing::{SigningKey, signer as connector_signer};
pub use crate::nango::NangoConfig;
pub use crate::native::models::{AesKey, OAuthClientMetadata};
#[cfg(feature = "providers")]
pub use crate::native::provider_registry::PreRegisteredProviders;
pub use crate::pipedream::api::{
    DEFAULT_API_URL as PIPEDREAM_DEFAULT_API_URL, DEFAULT_MCP_URL as PIPEDREAM_DEFAULT_MCP_URL,
    PipedreamConfig,
};
pub use connectors_core::models::ClientJwks;

/// How long one read of the rollout flag may take before it counts as off.
const FLAG_READ_TIMEOUT: Duration = Duration::from_secs(3);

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
    /// Nango Cloud, when this process has its secret key. It counts only
    /// for users on both `connect-v2` and `nango`, so only beside the
    /// connector.
    pub nango: Option<NangoSettings>,
    /// Composio, when this process has its API key. It serves the apps of
    /// the project's enabled auth configs, only for users on both
    /// `connect-v2` and `composio`, and only where no source above it does.
    pub composio: Option<ComposioSettings>,
    /// The connector service (ConnectV2), when this process is one of its
    /// OAuth clients (`CONNECTOR_CLIENT_ID`). Without it, nobody is on
    /// ConnectV2, whatever the flag says.
    pub connector: Option<ConnectorConfig>,
    /// The flag provider, when this process has its key. Without one,
    /// nobody is on ConnectV2.
    pub feature_flags: Option<FeatureFlagsConfig>,
    /// A local stack's switch putting every user on ConnectV2, PostHog
    /// unread. Refused outside [`Environment::Local`].
    pub connect_v2_local_rollout: bool,
    /// A local stack's switch putting every user on the `nango` flag,
    /// PostHog unread. It counts only beside ConnectV2 and with Nango's key.
    /// Refused outside [`Environment::Local`].
    pub nango_local_rollout: bool,
    /// A local stack's switch putting every user on the `composio` flag,
    /// PostHog unread. It counts only beside ConnectV2 and with Composio's
    /// key. Refused outside [`Environment::Local`].
    pub composio_local_rollout: bool,
    /// The public keys this process publishes as the connector's client
    /// (`GET /connectors/jwks.json`), read at startup; `None` publishes
    /// nothing (the route answers 404).
    pub client_jwks: Option<ClientJwks>,
}

/// The PostHog project the rollout flag is read from.
pub struct FeatureFlagsConfig {
    /// The project's regional ingestion origin.
    pub host: String,
    /// The project token.
    pub api_key: String,
}

/// Pipedream's client settings, and where it reports connect-flow outcomes.
pub struct PipedreamSettings {
    /// The client.
    pub client: PipedreamConfig,
    /// The webhook Pipedream posts connect-flow outcomes to, when this
    /// process serves one.
    pub webhook_uri: Option<String>,
}

/// Nango Cloud's settings: how to reach it. The apps it serves are its
/// environment's integrations, read from Nango.
pub struct NangoSettings {
    /// The environment's key and Nango's API origin.
    pub client: NangoConfig,
}

/// Composio's settings: how to reach it. The apps it serves are its
/// project's enabled auth configs, read from Composio.
pub struct ComposioSettings {
    /// The project's API key and Composio's API origin.
    pub client: ComposioConfig,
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
    /// The connector's pushed grant events, when this process is its client.
    pub connector_events: Option<ConnectorEvents>,
    /// The startup check of Macro's signed login to the connector, when this
    /// process is its client.
    pub connector_login_check: Option<ConnectorLoginCheck>,
    /// The public keys to publish as the connector's client.
    pub client_jwks: Option<ClientJwks>,
}

/// The connection services over every source this process is configured
/// for.
///
/// Native servers and the GitHub link are always on; Pipedream, the
/// connector service, Nango and Composio only with their credentials, and
/// each only for the users its side of the `connect-v2` flag reads (Nango
/// and Composio, like the connector, only flag on, and only for users on the
/// `nango` or `composio` flag too).
pub fn build<Auth: ProviderTokens + AccountLinks>(
    config: ConnectorsConfig,
    pool: PgPool,
    redis: Arc<redis::Client>,
    auth_service: Auth,
) -> Result<Connectors, Report> {
    compose(config, pool, redis, auth_service).map(|composed| composed.connectors)
}

/// [`build`], with the catalog and the server sign-ins the routes need.
///
/// The catalog lists every app a native source connects (the overlay
/// table and GitHub), with the
/// metadata shipped in `app_directory/native_apps.json`. With Pipedream it is
/// Pipedream's directory with those apps' native entries in place. Without
/// Pipedream, while the Pipedream outage flag is on for the user, or while
/// Pipedream's directory fails, it is the native catalog followed by the
/// stored snapshot of Pipedream's apps (`app_directory/pipedream_apps.json`)
/// as temporarily unavailable. A user on the `connect-v2` flag sees the
/// connector's apps and GitHub instead, and Nango's with the `nango` flag
/// on too, Composio's with the `composio` flag.
pub fn compose<Auth: ProviderTokens + AccountLinks>(
    config: ConnectorsConfig,
    pool: PgPool,
    redis: Arc<redis::Client>,
    auth_service: Auth,
) -> Result<Composed, Report> {
    let http =
        McpHttp::new(AddressPolicy::for_environment(config.environment)).map_err(Report::new)?;

    // Native servers, signed in to with Macro's own OAuth client. GitHub's
    // row only keeps the link's toggle and name; the link source owns it.
    let servers = PgServerRepo::new(pool.clone(), config.mcp_credentials_key);
    let oauth = Arc::new(OAuthService::new(
        servers.clone(),
        RedisOAuthStateStore::new(redis.clone()),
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
    // The connector service, with Macro as its OAuth client: grants sealed
    // with KMS, connections in their own table, connect flows in Redis.
    let connector = config
        .connector
        .map(|connector| {
            let grants = GrantsRepo::new(pool.clone(), connector.grant_cipher.clone());
            // Vendors' redirects resolve under the same address policy as
            // users' servers: no private addresses outside a local stack.
            let redirects =
                VendorRedirects::new(AddressPolicy::for_environment(config.environment))?;
            Ok::<_, Report>(Arc::new(ConnectorAccess::new(connector, grants, redirects)))
        })
        .transpose()?;
    // Its pushed events, verified against the keys it publishes at
    // `{api origin}/jwks.json` (fetched, never pinned).
    let connector_events = connector.clone().map(ConnectorEvents::new).transpose()?;
    let connector_login_check = connector.clone().map(ConnectorLoginCheck::new);

    let shipped = Arc::new(ShippedMetadata::load()?);
    // The app ids a hosted source's vendor slug is matched against.
    let app_ids = Arc::new(MacroAppIds::load()?);

    // The connector's catalog, which both hosted sources are below.
    let connector_apps = connector.clone().map(|access| {
        Arc::new(ConnectorApps(Arc::new(ConnectorAppCatalog(access)))) as Arc<dyn AppsAbove>
    });
    let above_connector = || match &connector_apps {
        Some(apps) => Above::new().with(SourceKind::ConnectV2, Arc::clone(apps)),
        None => Above::new(),
    };

    // Nango: its apps are its environment's integrations, read from Nango,
    // less any app the connector serves.
    let nango = config
        .nango
        .map(|settings| {
            let redirects =
                VendorRedirects::new(AddressPolicy::for_environment(config.environment))?;
            let vendor: Arc<dyn NangoVendor> = Arc::new(NangoClient::new(
                settings.client,
                config.environment,
                redirects,
            )?);
            let apps = Arc::new(NangoAppCatalog::new(
                Arc::clone(&vendor),
                Arc::clone(&app_ids),
                Arc::clone(&shipped),
                above_connector(),
            ));
            let source = NangoSource::new(vendor, NangoRepo::new(pool.clone()), Arc::clone(&apps))?;
            Ok::<_, Report>((Arc::new(source), apps))
        })
        .transpose()?;
    let nango_apps = nango.as_ref().map(|(_, apps)| Arc::clone(apps));

    // Composio: its apps are its project's enabled auth configs, read from
    // Composio, less any app the connector serves. Nango has its own flag,
    // so an app it serves too stays (logged): per user, the rules pick
    // Nango only for users on `nango`.
    let composio = config
        .composio
        .map(|settings| {
            let vendor: Arc<dyn ComposioVendor> =
                Arc::new(ComposioClient::new(settings.client, config.environment)?);
            let apps = Arc::new(ComposioAppCatalog::new(
                Arc::clone(&vendor),
                Arc::clone(&app_ids),
                Arc::clone(&shipped),
                above_connector(),
                nango_apps
                    .as_ref()
                    .map(|nango| Arc::clone(nango) as Arc<dyn AppsAbove>),
            ));
            let source = ComposioSource::new(
                vendor,
                ComposioRepo::new(pool.clone()),
                Arc::clone(&apps),
                Arc::new(RedisLinks::new(redis.clone())),
            );
            Ok::<_, Report>((Arc::new(source), apps))
        })
        .transpose()?;
    let composio_apps = composio.as_ref().map(|(_, apps)| Arc::clone(apps));

    let posthog = config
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
    // The Pipedream outage switch reads PostHog whether or not the
    // connector is configured; the catalog and the Pipedream source share
    // it.
    let outage: Arc<dyn PipedreamOutage> =
        Arc::new(CachedPipedreamOutageFlag::new(posthog.clone()));

    let mut sources: Vec<Arc<dyn Source<McpServer>>> = vec![native.clone(), Arc::new(github)];
    if let Some(client) = &pipedream {
        sources.push(Arc::new(PipedreamSource::new(
            client.clone(),
            HostedRepo::new(pool.clone(), Provider::Pipedream),
            Arc::clone(&outage),
        )));
    }
    if let Some((source, _)) = nango {
        sources.push(source);
    }
    if let Some((source, _)) = composio {
        sources.push(source);
    }
    if let Some(access) = &connector {
        sources.push(Arc::new(ConnectorSource::new(
            access.clone(),
            ConnectionsRepo::new(pool.clone()),
            Arc::new(RedisFlows::new(redis)),
        )));
    }

    // The rollout flag. A process without the connector reads nobody as on,
    // so a flag set before the connector's config is in place takes nothing
    // away.
    if config.connect_v2_local_rollout && !matches!(config.environment, Environment::Local) {
        return Err(rootcause::report!(
            "the local ConnectV2 rollout is for local stacks only"
        ));
    }
    if config.nango_local_rollout && !matches!(config.environment, Environment::Local) {
        return Err(rootcause::report!(
            "the local Nango rollout is for local stacks only"
        ));
    }
    if config.composio_local_rollout && !matches!(config.environment, Environment::Local) {
        return Err(rootcause::report!(
            "the local Composio rollout is for local stacks only"
        ));
    }
    let flags = connector.as_ref().and(posthog);
    let flag = SharedFlag(Arc::new(
        CachedRolloutFlags::new(flags)
            .everyone_on_connect_v2(config.connect_v2_local_rollout && connector.is_some())
            .everyone_on_nango(config.nango_local_rollout && connector.is_some())
            .everyone_on_composio(config.composio_local_rollout && connector.is_some()),
    ));

    let overlays = SharedOverlays(Arc::new(PgOverlayCatalog::new(pool)));
    let native_directory = Arc::new(NativeAppDirectory::new(
        overlays.clone(),
        Arc::clone(&shipped),
    ));
    let offline: Arc<dyn AppDirectory> = Arc::new(OfflineAppDirectory::new(
        Arc::clone(&native_directory),
        &ShippedMetadata::pipedream_snapshot()?,
    ));
    let live = pipedream.as_ref().map(|client| {
        Arc::new(MergedAppDirectory::new(
            native_directory,
            HostedAppDirectory::new(client.clone()),
            Arc::clone(&offline),
        )) as Arc<dyn AppDirectory>
    });
    let directory: Arc<dyn AppDirectory> =
        Arc::new(SwitchedAppDirectory::new(live, offline, outage));
    let connector_directory = connector.map(|access| {
        let catalog: Arc<dyn ConnectorAppCatalogPort> = Arc::new(ConnectorAppCatalog(access));
        let directory = |with_nango: bool, with_composio: bool| {
            let mut directory =
                ConnectorAppDirectory::new(Arc::clone(&catalog), Arc::clone(&shipped), Vec::new());
            if let (Some(apps), true) = (&nango_apps, with_nango) {
                directory = directory.with_hosted(
                    ConnectionProvider::Nango,
                    Arc::clone(apps) as Arc<dyn AppsAbove>,
                );
            }
            if let (Some(apps), true) = (&composio_apps, with_composio) {
                directory = directory.with_hosted(
                    ConnectionProvider::Composio,
                    Arc::clone(apps) as Arc<dyn AppsAbove>,
                );
            }
            Arc::new(directory) as Arc<dyn AppDirectory>
        };
        OnDirectories {
            connector: directory(false, false),
            nango: directory(true, false),
            composio: directory(false, true),
            nango_and_composio: directory(true, true),
        }
    });
    let directory: Arc<dyn AppDirectory> = Arc::new(FlaggedAppDirectory::new(
        flag.clone(),
        directory,
        connector_directory,
    ));

    let connectors = Connectors::new(
        sources,
        Some(native as Arc<dyn ServerDirectory<McpServer>>),
        flag,
        overlays.clone(),
        HostedAppsFor(nango_apps.map(SharedNangoApps)),
        HostedAppsFor(composio_apps.map(SharedComposioApps)),
    );

    Ok(Composed {
        catalog: Catalog::new(directory, connectors.clone()),
        sign_ins: ServerSignIns::new(Arc::new(sign_in), overlays),
        connectors,
        connector_events,
        connector_login_check,
        client_jwks: config.client_jwks,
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

/// One rollout flag and its per-user cache, read by the services and the
/// catalog.
#[derive(Clone)]
struct SharedFlag(Arc<CachedRolloutFlags<PostHogFeatureFlags>>);

impl RolloutFlagReader for SharedFlag {
    async fn read(&self, user: &MacroUserIdStr<'static>) -> Result<RolloutFlags, Report> {
        self.0.read(user).await
    }
}

/// A hosted source's apps when this process has the source, else none.
struct HostedAppsFor<R>(Option<R>);

impl<R: HostedAppsReader> HostedAppsReader for HostedAppsFor<R> {
    async fn read(&self) -> HostedApps {
        match &self.0 {
            Some(apps) => apps.read().await,
            None => HostedApps::default(),
        }
    }
}
