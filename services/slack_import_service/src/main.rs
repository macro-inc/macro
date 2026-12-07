#![deny(missing_docs)]
// Independent heartbeat/select futures wrap the composed importer and SDK streams.
#![recursion_limit = "256"]
//! Independent Slack archive queue worker and durable recovery composition root.

use chrono::{DateTime, Utc};
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use import_outbound::pg_import_repo::PgImportRepo;
use macro_entrypoint::{MacroEntrypoint, shutdown_signal};
use macro_env::Environment;
use macro_queues::{SlackImportDlq, SlackImportQueue};
use macro_rpc::tls::InternalRpcCredentials;
use search_processing_rpc::client::SearchProcessingRpcClient;
use service_urls::{SearchProcessingRpcIdentity, SearchProcessingRpcUrl};
use slack_import_worker::{
    composition::{
        authorizer::WorkerAuthorizer, channel_sink::ChannelImportSink,
        reference_reconciliation::WorkerReferenceReconciler,
    },
    config::Config,
};
use sqlx::postgres::PgPoolOptions;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use {
    slack_integration_core::importer::ConversationImporter,
    slack_integration_core::importer::ImporterConfig,
    slack_integration_core::maintenance::ImportMaintenance,
    slack_integration_core::models::ImportError, slack_integration_core::models::ImportLimits,
    slack_integration_core::ports::Clock, slack_integration_inbound::worker,
    slack_integration_outbound::import_ledger::CanonicalImportLedger,
    slack_integration_outbound::pg_slack_import_repo::PgSlackImportRepo,
    slack_integration_outbound::s3_storage::S3ImportStorage,
    slack_integration_outbound::search_backfill::RpcSearchBackfill,
    slack_integration_outbound::sqs_queue::SqsImportQueue,
};

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let entrypoint = MacroEntrypoint::default().init();
    let result = run().await;
    entrypoint.shutdown();
    result
}

async fn run() -> Result<(), rootcause::Report> {
    let config = macro_config::ConfigLoader::load::<Config>()?;
    let worker_config = config.worker()?;
    let environment = Environment::new_or_prod();
    let credentials = InternalRpcCredentials::load()?;
    let _certificate_expiry =
        macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)?;
    let search = RpcSearchBackfill::new(SearchProcessingRpcClient::connect(
        &SearchProcessingRpcUrl::new_for_environment(environment)?,
        &SearchProcessingRpcIdentity::default_for_environment(environment),
        &credentials,
    )?);
    let limits = ImportLimits::default();
    let pool = PgPoolOptions::new()
        // Leave capacity for lease heartbeats while imports hold transactions.
        .max_connections(12)
        .acquire_timeout(std::time::Duration::from_secs(20))
        .connect(config.database_url.as_ref())
        .await
        .map_err(|_| ImportError::Retryable)?;
    let repo = PgSlackImportRepo::new(pool.clone(), limits);
    let authorizer = WorkerAuthorizer::new(
        pool.clone(),
        EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone())),
    );
    let sink = ChannelImportSink::new(pool.clone(), authorizer.clone(), limits)?;
    let storage = S3ImportStorage::new(
        macro_aws_config::s3_client().await,
        config.upload_staging_bucket,
        limits,
    )?;
    let sqs = aws_sdk_sqs::Client::new(&macro_aws_config::get_macro_aws_config().await);
    let queue = SqsImportQueue::new(sqs, &SlackImportQueue::new(), &SlackImportDlq::new())
        .await
        .map_err(|error| *error.current_context())?;
    let importer = ConversationImporter::new(
        repo.clone(),
        storage,
        CanonicalImportLedger::new(PgImportRepo::new(pool.clone())),
        sink.clone(),
        sink,
        authorizer,
        ImporterConfig { limits },
    )?;
    let maintenance = ImportMaintenance::new(
        repo,
        queue.clone(),
        search,
        SystemClock,
        WorkerReferenceReconciler::new(pool, limits),
    );
    let stop = CancellationToken::new();
    let signal = async {
        shutdown_signal().await;
        stop.cancel();
    };
    let owner = Uuid::now_v7().try_into()?;
    tokio::join!(
        worker::run(
            &importer,
            &maintenance,
            &queue,
            owner,
            worker_config,
            stop.clone()
        ),
        signal
    );
    Ok(())
}
