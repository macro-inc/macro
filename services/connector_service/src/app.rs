//! The composition root: builds every adapter from the checked settings,
//! checks the catalog, serves both listeners and runs the scheduler until a
//! shutdown signal.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use connector_core::catalog::{CatalogEnv, DefinitionCatalog};
use connector_core::model::{Error, ProviderId};
use connector_core::ports::outbound::{Clock, Ids, MacroTokens, Secrets};
use connector_core::service::{AliasOrigin, ConnectorService, Ports, ServiceConfig};
use connector_inbound::{EdgeState, private_router, public_router};
use connector_outbound::events::{PgEvents, WebhookDelivery};
use connector_outbound::postgres::{
    MIGRATOR, PgAudit, PgClientRegistry, PgConnectionRepo, PgRefreshLock, PgSessionRepo,
};
use connector_outbound::seal::{AesSealer, Sealer};
use connector_outbound::secrets::{AwsSecrets, DEFAULT_TTL, LocalSecrets, ServiceSecrets};
use connector_outbound::system::{ForwardedIds, OsIds, SystemClock};
use connector_outbound::tokens::JwtMacroTokens;
use connector_outbound::transport::{ReqwestTransport, TransportConfig};
use connector_outbound::vault::KmsVault;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_entrypoint::shutdown_signal;
use macro_kms::{AwsKms, KmsKeyId};
use rootcause::{Report, report};
use secretsmanager_client::SecretsManagerClient;
use service_urls::{
    AppServiceUrl, ConnectorEventsUrl, ConnectorHostedUrl, ConnectorLegacyPublicUrl,
    ConnectorPublicUrl, Url,
};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::config::{SecretsSource, Settings};
use crate::health;
use crate::scheduler::{self, DeliverEvents, ExpireSessions, RefreshDue};

/// Providers whose registered OAuth callback is on the legacy public host
/// (`ConnectorLegacyPublicUrl`) where a deployment has one: dev's Slack app.
/// Dev's Dialpad app holds it too, but has no definition yet.
const LEGACY_CALLBACK_PROVIDERS: &[&str] = &["slack"];
/// How long to wait for a pooled database connection.
const DB_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a refresh waits for another refresh of its connection; also the
/// lock pool's acquire timeout, so a busy pool doesn't cut the wait short.
const REFRESH_LOCK_WAIT: Duration = Duration::from_secs(30);
/// How long shutdown waits for scheduled rounds in progress.
const SCHEDULER_DRAIN: Duration = Duration::from_secs(20);

/// The service's `Ids`: OS randomness, with the session prefix and dev's
/// callback forward when a local run sets them.
fn ids(settings: &Settings) -> Arc<dyn Ids> {
    let os = match &settings.session_prefix {
        Some(prefix) => {
            tracing::warn!(
                prefix = prefix.as_str(),
                "session IDs and OAuth states start with a prefix"
            );
            OsIds::with_session_prefix(prefix.clone())
        }
        None => OsIds::default(),
    };
    match &settings.callback_forward {
        Some(forward) => {
            tracing::warn!(
                key = forward.key(),
                port = forward.port(),
                "OAuth states start fwd.<key>.<port>.: dev's callback forward sends this run's \
                 callbacks here"
            );
            Arc::new(ForwardedIds::new(os, forward))
        }
        None => Arc::new(os),
    }
}

/// `connector_service migrate`: applies the database migrations and returns.
/// Reads nothing but the database URL; the boot applies them again, which is
/// a no-op once they ran.
pub(crate) async fn migrate(database_url: &str) -> Result<(), Report> {
    let pool = connect(database_url, 1, DB_ACQUIRE_TIMEOUT).await?;
    let result = run_migrations(&pool).await;
    pool.close().await;
    result
}

/// Applies every migration not yet applied.
async fn run_migrations(pool: &PgPool) -> Result<(), Report> {
    MIGRATOR.run(pool).await.map_err(|e| {
        report!("running the connector database migrations failed").attach(e.to_string())
    })?;
    tracing::info!("connector database migrated");
    Ok(())
}

/// Runs the service until a shutdown signal.
pub(crate) async fn run(settings: Settings) -> Result<(), Report> {
    let aws = macro_aws_config::get_macro_aws_config().await;

    let pool = connect(
        &settings.database_url,
        settings.database_max_connections,
        DB_ACQUIRE_TIMEOUT,
    )
    .await?;
    // The refresh lock holds a connection per connection refreshing on this
    // instance: its own pool, so refreshes can't starve the repositories.
    let lock_pool = connect(
        &settings.database_url,
        settings.refresh_lock_max_connections,
        REFRESH_LOCK_WAIT,
    )
    .await?;
    run_migrations(&pool).await?;

    let (secrets, service_secrets) = secrets(&settings.secrets, &aws).await?;
    let sealer: Arc<dyn Sealer> = Arc::new(AesSealer::new(&service_secrets.sealer)?);
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::default());
    let ids = ids(&settings);
    let vault = KmsVault::new(
        AwsKms::new(&aws),
        KmsKeyId::new(settings.kms_key_id.clone())?,
    );
    let tokens = macro_tokens(&settings, &aws).await?;

    let delivery = WebhookDelivery::new(
        pool.clone(),
        clock.clone(),
        ConnectorEventsUrl::new()?.parse_url()?,
        service_secrets.webhook_signing_key,
    )?;
    let clients = Arc::new(PgClientRegistry::new(pool.clone(), sealer.clone()));

    let ports = Ports {
        http: Arc::new(ReqwestTransport::new(TransportConfig::default())?),
        connections: Arc::new(PgConnectionRepo::new(pool.clone())),
        sessions: Arc::new(PgSessionRepo::new(pool.clone(), sealer)),
        vault: Arc::new(vault),
        secrets: secrets.clone(),
        clients: clients.clone(),
        refresh_lock: Arc::new(PgRefreshLock::new(lock_pool).with_wait(REFRESH_LOCK_WAIT)),
        events: Arc::new(PgEvents::new(pool.clone(), clock.clone())),
        audit: Arc::new(PgAudit::new(pool)),
        clock: clock.clone(),
        ids,
    };

    let config = service_config(&settings)?;
    let catalog = Arc::new(DefinitionCatalog::new(
        connector_defs::definitions()?,
        CatalogEnv {
            secrets,
            clients,
            clock,
            public_origin: config.public_origin.clone(),
        },
    ));
    check_catalog(&catalog).await?;
    let service = Arc::new(ConnectorService::new(ports, catalog, config));

    let cancel = CancellationToken::new();
    let jobs = TaskTracker::new();
    start_jobs(&settings, &jobs, &cancel, &service, delivery);

    let state = EdgeState::new(service, tokens);
    let private = private_router(state.clone()).merge(health::router());
    let public = public_router(state).merge(health::router());
    let served = serve(&settings, private, public, cancel.clone()).await;

    cancel.cancel();
    jobs.close();
    if tokio::time::timeout(SCHEDULER_DRAIN, jobs.wait())
        .await
        .is_err()
    {
        tracing::warn!(
            timeout_secs = SCHEDULER_DRAIN.as_secs(),
            "scheduled rounds still running at shutdown"
        );
    }
    served
}

async fn connect(
    url: &str,
    max_connections: u32,
    acquire_timeout: Duration,
) -> Result<PgPool, Report> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(acquire_timeout)
        .connect(url)
        .await
        .map_err(|e| report!("connecting to the connector database failed").attach(e.to_string()))
}

/// The provider secrets and the service's own section, read once now so a
/// missing or malformed secret stops the boot.
async fn secrets(
    source: &SecretsSource,
    aws: &aws_types::SdkConfig,
) -> Result<(Arc<dyn Secrets>, ServiceSecrets), Report> {
    match source {
        SecretsSource::LocalFile(path) => {
            tracing::warn!(
                path = %path.display(),
                "reading secrets from a local file (local development only)"
            );
            let local = LocalSecrets::from_file(path)?;
            let service = local
                .service()
                .map_err(|_| report!("the secrets file has no service section"))?;
            Ok((Arc::new(local), service))
        }
        SecretsSource::Aws(secret_ids) => {
            let remote = AwsSecrets::new(aws, secret_ids.clone(), DEFAULT_TTL);
            remote.load().await?;
            let service = remote
                .service()
                .await
                .map_err(|_| report!("no connector secret has a service section"))?;
            Ok((Arc::new(remote), service))
        }
    }
}

/// Macro user token verification, as every Macro service does it.
async fn macro_tokens(
    settings: &Settings,
    aws: &aws_types::SdkConfig,
) -> Result<Arc<dyn MacroTokens>, Report> {
    let secrets_manager = SecretsManagerClient::new(aws_sdk_secretsmanager::Client::new(aws));
    let args = JwtValidationArgs::new_with_secret_manager(settings.environment, &secrets_manager)
        .await
        .map_err(|e| {
            report!("loading Macro token verification keys failed").attach(e.to_string())
        })?;
    Ok(Arc::new(JwtMacroTokens::new(args)))
}

fn service_config(settings: &Settings) -> Result<ServiceConfig, Report> {
    let public_origin = ConnectorPublicUrl::new()?.parse_url()?;
    let legacy_origin = ConnectorLegacyPublicUrl::new()?.parse_url()?;
    // Differs only when overridden, for a local run behind dev's state forward.
    let hosted_origin = ConnectorHostedUrl::new()?.parse_url()?;
    let hosted_origin = (hosted_origin != public_origin).then(|| {
        tracing::warn!(
            hosted_origin = %hosted_origin,
            public_origin = %public_origin,
            "hosted pages are linked on another origin than the public one (local testing only)"
        );
        hosted_origin
    });
    let callback_origins: Vec<Url> = vec![AppServiceUrl::new()?.parse_url()?];

    let alias_origins = if legacy_origin == public_origin {
        Vec::new()
    } else {
        vec![AliasOrigin {
            origin: legacy_origin,
            callback_for: LEGACY_CALLBACK_PROVIDERS
                .iter()
                .map(|id| ProviderId((*id).to_owned()))
                .collect(),
        }]
    };

    Ok(ServiceConfig {
        public_origin,
        hosted_origin,
        alias_origins,
        callback_origins,
        session_ttl_secs: settings.session_ttl_secs,
        refresh_early_secs: settings.refresh_early_secs,
        cimd_partitions: settings
            .cimd_partitions
            .iter()
            .map(|partition| partition.as_str().to_owned())
            .collect(),
    })
}

/// Every definition checked with its secrets and hooks; a failure stops the
/// boot with one `provider: where: problem` line per problem.
async fn check_catalog(catalog: &DefinitionCatalog) -> Result<(), Report> {
    catalog.check().await.map_err(catalog_report)?;
    tracing::info!("provider catalog checked");
    Ok(())
}

/// The failed check as a report with one attachment per problem, so each
/// prints on its own line.
fn catalog_report(error: Error) -> Report {
    const FAILED: &str = "the provider catalog failed its startup check";
    match error {
        Error::Invalid(problems) => problems.lines().fold(
            report!("{FAILED} ({} problems)", problems.lines().count()),
            |report, problem| report.attach(problem.to_owned()),
        ),
        other => report!("{FAILED}").attach(other.to_string()),
    }
}

fn start_jobs(
    settings: &Settings,
    jobs: &TaskTracker,
    cancel: &CancellationToken,
    service: &Arc<ConnectorService>,
    delivery: WebhookDelivery,
) {
    scheduler::spawn(
        jobs,
        cancel.clone(),
        settings.deliver.interval,
        DeliverEvents {
            delivery,
            limit: settings.deliver.batch,
        },
    );

    scheduler::spawn(
        jobs,
        cancel.clone(),
        settings.refresh.interval,
        RefreshDue {
            housekeeping: service.clone(),
            horizon_secs: settings.refresh_horizon_secs,
            limit: settings.refresh.batch,
        },
    );
    scheduler::spawn(
        jobs,
        cancel.clone(),
        settings.expire.interval,
        ExpireSessions {
            housekeeping: service.clone(),
        },
    );
}

/// Serves the private and public routers on their own ports until a
/// shutdown signal, then drains both.
async fn serve(
    settings: &Settings,
    private: Router,
    public: Router,
    cancel: CancellationToken,
) -> Result<(), Report> {
    let private_listener = bind(settings.private_port).await?;
    let public_listener = bind(settings.public_port).await?;
    tracing::info!(
        private_port = settings.private_port,
        public_port = settings.public_port,
        "connector service listening"
    );

    let signal = cancel.clone();
    tokio::spawn(async move {
        tokio::select! {
            () = shutdown_signal() => signal.cancel(),
            () = signal.cancelled() => {}
        }
    });

    let private_cancel = cancel.clone();
    let private = axum::serve(private_listener, private)
        .with_graceful_shutdown(async move { private_cancel.cancelled().await });
    let public = axum::serve(public_listener, public)
        .with_graceful_shutdown(async move { cancel.cancelled().await });

    tokio::try_join!(
        async {
            private
                .await
                .map_err(|e| report!("the private listener failed").attach(e.to_string()))
        },
        async {
            public
                .await
                .map_err(|e| report!("the public listener failed").attach(e.to_string()))
        },
    )?;
    tracing::info!("connector service stopped");
    Ok(())
}

async fn bind(port: u16) -> Result<TcpListener, Report> {
    let address = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    TcpListener::bind(address)
        .await
        .map_err(|e| report!("binding port {port} failed").attach(e.to_string()))
}
