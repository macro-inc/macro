//! Serving the API.

use crate::outbound::ses::SesMailer;
use crate::{
    config::Config,
    router::{Components, router},
};
use connect_admin::domain::operator::OperatorAuth;
use connect_api_connectors::outbound::{
    autodesk::AutodeskApi, google_drive::GoogleDriveApi, google_rest::GoogleApis,
    highlevel::HighLevelApi, slack::SlackApi,
};
use connect_connections::domain::oauth::OAuthService;
use connect_connections::domain::{ConnectionsService, GrantCipher};
use connect_connections::outbound::cipher::{EnvelopeCipher, KmsKeyWrapper, LocalKeyWrapper};
use connect_connections::outbound::oauth::VendorOAuth;
use connect_core::domain::ports::SlackBots;
use connect_gateway::outbound::VendorMcp;
use connect_store::{MIGRATOR, PostgresRepository};
use macro_aws_config::{SdkConfig, get_macro_aws_config};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument as _;

/// Migrates the database, then serves the API on `PORT` until `shutdown` is
/// cancelled, and refreshes idle grants meanwhile.
pub fn run(
    config: &Config,
    shutdown: CancellationToken,
) -> impl Future<Output = Result<(), rootcause::Report>> + '_ {
    run_inner(config, shutdown)
}

async fn run_inner(config: &Config, shutdown: CancellationToken) -> Result<(), rootcause::Report> {
    let pool = connect_store::pool(&config.database_url).await?;
    MIGRATOR.run(&pool).await?;
    let listener = TcpListener::bind(("0.0.0.0", config.port)).await?;
    serve(config, pool, listener, shutdown).await
}

/// How long an in-flight sweep round may still take once the HTTP drain is
/// done. ECS stops the task 60 s after SIGTERM; a refresh takes at most 20 s.
const SWEEP_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);

/// Serves the API over a migrated database on `listener` until `shutdown` is
/// cancelled; then lets a running grant sweep round finish.
pub(crate) async fn serve(
    config: &Config,
    pool: sqlx::PgPool,
    listener: TcpListener,
    shutdown: CancellationToken,
) -> Result<(), rootcause::Report> {
    let apps = config.apps;
    let seeds = PostgresRepository::new(pool.clone());
    for customer in &config.customers {
        seeds
            .seed_customer(&customer.name, &customer.key, &customer.origins)
            .await
            .map_err(rootcause::Report::new)?;
    }
    // Loaded once, and only for KMS or SES: mock and local runs need no AWS.
    let aws: Option<SdkConfig> = if config.kms_key_id.is_some() || config.admin_email_from.is_some()
    {
        Some(get_macro_aws_config().await)
    } else {
        None
    };
    let wrapper: Arc<dyn connect_connections::outbound::cipher::KeyWrapper> =
        if let Some((key_id, aws)) = config.kms_key_id.as_ref().zip(aws.as_ref()) {
            Arc::new(KmsKeyWrapper::new(
                aws_sdk_kms::Client::new(aws),
                key_id.clone(),
            ))
        } else if let Some(key) = &config.local_wrapping_key {
            Arc::new(LocalKeyWrapper::from_base64(key).map_err(rootcause::Report::new)?)
        } else {
            return Err(rootcause::Report::new(crate::config::ConfigError::Missing(
                "CONNECT_KMS_KEY_ID or CONNECT_LOCAL_WRAPPING_KEY",
            ))
            .into());
        };
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(wrapper));
    let mailer: Option<Arc<SesMailer>> =
        config
            .admin_email_from
            .as_ref()
            .zip(aws.as_ref())
            .map(|(from, aws)| {
                Arc::new(SesMailer::new(
                    aws_sdk_sesv2::Client::new(aws),
                    from.clone(),
                ))
            });
    // `/admin` needs both its factors: the emailed code and the TOTP code.
    let admin = mailer
        .clone()
        .zip(config.admin_totp.clone())
        .map(|(mailer, totp)| {
            Arc::new(connect_admin::inbound::Admin::new(
                Arc::new(connect_store::PgAdminStore::new(pool.clone())),
                apps,
                mailer,
                totp,
            ))
        });
    let mcp_http = VendorMcp::new().map_err(rootcause::Report::new)?;
    let (google_drive, google_apis, slack, autodesk, highlevel) = match &config.vendor_mocks {
        Some(mocks) => mocks.api_clients().map_err(rootcause::Report::new)?,
        None => (
            GoogleDriveApi::new().map_err(rootcause::Report::new)?,
            GoogleApis::new().map_err(rootcause::Report::new)?,
            SlackApi::new().map_err(rootcause::Report::new)?,
            AutodeskApi::new().map_err(rootcause::Report::new)?,
            HighLevelApi::new().map_err(rootcause::Report::new)?,
        ),
    };
    // The OAuth service tells the Homes when Slack connects or disconnects,
    // and the Homes ask it for the bot: it's theirs weakly, once it exists.
    let bots = Arc::new(connect_api_connectors::slack_home::OAuthBots::default());
    let slack_homes = connect_api_connectors::slack_home::SlackHomes::new(
        Arc::new(connect_store::PgSlackHomeStore::new(pool.clone())),
        slack.clone(),
        bots.clone(),
        &config.public_url,
    );
    let repository = Arc::new(PostgresRepository::new(pool));
    let oauth = Arc::new(
        OAuthService::new(
            repository.clone(),
            cipher,
            Arc::new(VendorOAuth::new().map_err(rootcause::Report::new)?),
            apps,
            config.public_url.clone(),
            config.own_apps.clone(),
        )
        .with_retired_own_apps(config.retired_own_apps.clone())
        .with_legacy_host(config.legacy_host.clone())
        .with_whole_grants_shared_with(config.whole_grants_shared_with.clone())
        .with_slack_home(Arc::new(slack_homes.clone())),
    );
    let oauth_bots: Arc<dyn SlackBots> = oauth.clone();
    bots.set(&oauth_bots);
    let tasks = TaskTracker::new();
    tasks.spawn(keep_grants_alive(oauth.clone(), shutdown.child_token()));
    macro_tower_layers::spawn_starvation_detector(Duration::from_millis(250));
    tracing::info!(
        port = listener.local_addr()?.port(),
        "connect_api listening"
    );
    let components = Components {
        apps,
        accounts: repository.clone(),
        connections: Arc::new(ConnectionsService::new(repository.clone())),
        customers: repository,
        operator: Arc::new(OperatorAuth::new(
            config.operator_key_hashes.clone(),
            config.admin_totp.clone(),
        )),
        oauth,
        mcp_http,
        google_drive,
        google_apis,
        slack,
        autodesk,
        highlevel,
        admin,
        mailer: mailer.map(|mailer| mailer as Arc<dyn connect_accounts::domain::Mailer>),
        signup_daily_limit: config.signup_daily_limit,
    };
    axum::serve(
        listener,
        router(components)
            // The API connectors record tool calls through it, and the disconnect
            // pages read its links (see `slack_home`).
            .layer(axum::Extension(slack_homes)),
    )
    // Ctrl-C locally, SIGTERM from ECS: either drains in-flight requests
    // before the task stops, instead of ECS killing it mid-call.
    .with_graceful_shutdown(shutdown.clone().cancelled_owned())
    .await?;
    tasks.close();
    if tokio::time::timeout(SWEEP_DRAIN_TIMEOUT, tasks.wait())
        .await
        .is_err()
    {
        tracing::warn!(
            timeout_seconds = SWEEP_DRAIN_TIMEOUT.as_secs(),
            "grant sweep still running at shutdown"
        );
    }
    Ok(())
}

/// How often each task looks for grants due a refresh: idle ones whose
/// refresh token is running out, and ones whose last refresh the vendor
/// failed, which must be tried again inside the vendor's reuse interval
/// (Atlassian's is ten minutes). Tasks sweep side by side; a grant's lock has
/// one refresh it.
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(60);

/// Refreshes grants nobody is using before their refresh token ends, until
/// `shutdown` (see `OAuthService::refresh_idle_grants`). A round is never cut
/// short: dropping a refresh after the vendor rotated the refresh token would
/// lose the new one.
async fn keep_grants_alive(oauth: Arc<OAuthService>, shutdown: CancellationToken) {
    let mut ticks = tokio::time::interval(KEEP_ALIVE_INTERVAL);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            () = shutdown.cancelled() => return,
            _ = ticks.tick() => {}
        }
        let round = tracing::info_span!("connect.grants.sweep", checked = tracing::field::Empty);
        sweep_round(&oauth, round.clone()).instrument(round).await;
    }
}

/// One sweep round, in its own span.
async fn sweep_round(oauth: &OAuthService, round: tracing::Span) {
    match oauth.refresh_idle_grants().await {
        Ok(0) => {
            round.record("checked", 0);
        }
        Ok(checked) => {
            round.record("checked", checked);
            tracing::info!(checked, "idle grants refreshed");
        }
        Err(error) => tracing::warn!(error = %error, "idle grant sweep failed"),
    }
}

#[cfg(test)]
mod test;
