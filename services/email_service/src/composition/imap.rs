//! The in-process IMAP engine: one per email process, on its own small pool.
use crate::config::Config;
use imap_engine_core::ports::Notifier;
use imap_engine_core::service::Engine;
use imap_engine_core::service::RuntimePorts;
use imap_engine_core::service::VerificationScopeKey;
use imap_engine_outbound::crypto::KmsCipher;
use imap_engine_outbound::discovery::MailDiscovery;
use imap_engine_outbound::network::Connector;
use imap_engine_outbound::network::LocalEndpoints;
use imap_engine_outbound::postgres::PgConfigurationFeed;
use imap_engine_outbound::postgres::PgRepository;
use imap_engine_outbound::protocol::ProtocolTransport;
use macro_env::Environment;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::{sync::Arc, time::Duration};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

/// Connections the engine may hold. Its actors, LISTEN and verification
/// writes stay off the email service's own pool.
const ENGINE_POOL_CONNECTIONS: u32 = 10;
/// Idle engine connections close well before the scheduler's next poll.
const ENGINE_POOL_IDLE: Duration = Duration::from_secs(10);

/// Build the engine. `tasks` and `shutdown` are the process's own: admitted
/// submissions and, when the process calls `run`, account actors are tracked
/// there and drained on shutdown.
pub fn imap_engine<'config>(
    config: &'config Config,
    notifier: Arc<dyn Notifier>,
    tasks: TaskTracker,
    shutdown: CancellationToken,
) -> impl std::future::Future<Output = anyhow::Result<Arc<Engine>>> + 'config {
    build(config, notifier, tasks, shutdown)
}

async fn build(
    config: &Config,
    notifier: Arc<dyn Notifier>,
    tasks: TaskTracker,
    shutdown: CancellationToken,
) -> anyhow::Result<Arc<Engine>> {
    // async-imap logs raw protocol commands through log::trace, LOGIN included.
    log::set_max_level(log::LevelFilter::Warn);
    let endpoint_map = config
        .imap_test_endpoint_map
        .value()
        .filter(|value| !value.is_empty());
    let trust_root = config
        .imap_test_trust_root_pem
        .value()
        .filter(|value| !value.is_empty());
    if (endpoint_map.is_some() || trust_root.is_some())
        && !matches!(config.environment, Environment::Local)
    {
        anyhow::bail!("IMAP test overrides require the local environment");
    }
    let connector = Connector::new(LocalEndpoints {
        addresses: endpoint_map
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default(),
        trust_root_pem: trust_root.map(str::to_owned),
    })?;
    let pool = engine_pool(config.macro_db_url.as_ref())?;
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let aws = macro_aws_config::get_macro_aws_config().await;
    Ok(Arc::new(
        Engine::new(
            VerificationScopeKey::derive(config.internal_api_key.as_ref())?,
            repository.clone(),
            Arc::new(KmsCipher::new(
                macro_kms::AwsKms::new(&aws),
                config.imap_credential_kms_key_id.to_string().parse()?,
            )?),
            Arc::new(ProtocolTransport::new(connector).with_settings(repository.clone())),
            tasks,
            shutdown,
            RuntimePorts {
                settings: repository,
                notifier,
                discovery: Arc::new(MailDiscovery::new(
                    service_urls::ThunderbirdAutoconfigUrl::new_for_environment(
                        config.environment,
                    )?,
                )),
                configuration: Arc::new(PgConfigurationFeed::new(pool)),
            },
        )
        .with_shutdown_drain(crate::shutdown::SUBMISSION_DRAIN),
    ))
}

/// The engine opens no connection before it is used, and bounds every
/// statement at 30 seconds.
pub(crate) fn engine_pool(url: &str) -> Result<sqlx::PgPool, sqlx::Error> {
    let options = url
        .parse::<PgConnectOptions>()?
        .application_name("imap_engine");
    Ok(PgPoolOptions::new()
        .min_connections(0)
        .max_connections(ENGINE_POOL_CONNECTIONS)
        .idle_timeout(ENGINE_POOL_IDLE)
        .after_connect(|connection, _| {
            Box::pin(async move {
                sqlx::query!(
                    r#"
                    SET statement_timeout = '30s'
                    "#,
                )
                .execute(connection)
                .await?;
                Ok(())
            })
        })
        .connect_lazy_with(options))
}

#[cfg(test)]
mod test;

/// The passive provider classification enrollment shows before verification.
pub fn imap_provider_hints() -> Arc<dyn imap_engine_core::inbound_ports::ImapProviderHints> {
    Arc::new(imap_engine_outbound::provider_hint::ProviderHints::default())
}
