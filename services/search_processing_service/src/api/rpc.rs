//! Transport setup, backfill adapter, and bounded drain for the internal gRPC listener.

use std::{net::Ipv4Addr, sync::Arc, time::Duration};

use anyhow::Context as _;
use macro_rpc::server::{ServerBuilder, ServerSettings};
use search_processing_rpc::{Backfill, BackfillError, BackfillStatus, ChannelBackfill, JobId};
use service_urls::SearchProcessingServiceRpcUrl;
use tokio::net::TcpListener;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument as _;

use crate::{
    BackfillServiceImpl,
    api::context::ApiContext,
    config::Config,
    domain::{
        jobs::{BackfillJobs, JobStatus},
        models::{ChannelBackfillRequest, DeletionFilter},
        service::BackfillService as _,
    },
};

/// Re-spread long-lived HTTP/2 connections behind the L4 NLB across tasks and
/// let callers present rotated certificates.
const INTERNAL_RPC_MAX_CONNECTION_AGE: Duration = Duration::from_secs(30 * 60);
/// Grace window after GOAWAY before dropping connections, sized so RPC drain
/// plus the 10s event-broker drain fits inside the 40s ECS `stopTimeout`.
const INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE: Duration = Duration::from_secs(15);
/// Hard cap on waiting for in-flight RPC tasks during shutdown.
const INTERNAL_RPC_DRAIN_TIMEOUT: Duration = Duration::from_secs(20);

struct BackfillRpc {
    service: Arc<BackfillServiceImpl>,
    jobs: BackfillJobs,
    tasks: TaskTracker,
}

impl Backfill for BackfillRpc {
    type Error = BackfillError;

    async fn start_channel_backfill(
        &self,
        request: ChannelBackfill,
    ) -> Result<JobId, BackfillError> {
        let req = ChannelBackfillRequest {
            channel_ids: Some(request.channels.into_ids()),
            deletion_filter: match request.deletion_filter {
                search_processing_rpc::DeletionFilter::Any => DeletionFilter::Any,
                search_processing_rpc::DeletionFilter::Active => DeletionFilter::Active,
                search_processing_rpc::DeletionFilter::Deleted => DeletionFilter::Deleted,
            },
            index_override: None,
        };
        let service = self.service.clone();
        let jobs = self.jobs.clone();
        // A deadline or disconnect may drop the handler after DynamoDB
        // accepted the receipt. Finish admitting that job independently.
        let job = self
            .tasks
            .spawn(
                async move {
                    jobs.spawn("channels", move |progress, cancel| async move {
                        service.backfill_channels(req, progress, cancel).await
                    })
                    .await
                }
                .in_current_span(),
            )
            .await
            .context("backfill admission task failed")
            .and_then(|result| result)
            .inspect_err(|error| tracing::error!(?error, "failed to start channel backfill"))
            .map_err(|_| BackfillError::RegistryUnavailable)?;

        let receipt: uuid::Uuid = job
            .as_str()
            .parse()
            .map_err(|_| BackfillError::RegistryUnavailable)?;
        receipt
            .try_into()
            .map_err(|_| BackfillError::RegistryUnavailable)
    }

    async fn get_backfill_job(&self, job: JobId) -> Result<BackfillStatus, BackfillError> {
        let id = job.into_uuid();
        let snapshot = self
            .jobs
            .snapshot(&id.to_string().into())
            .await
            .inspect_err(|error| {
                tracing::error!(job_id = %id, ?error, "failed to read backfill job snapshot")
            })
            .map_err(|_| BackfillError::RegistryUnavailable)?
            .ok_or(BackfillError::JobNotFound)?;

        Ok(match snapshot.status {
            JobStatus::Running => BackfillStatus::Running,
            JobStatus::Completed => BackfillStatus::Completed,
            JobStatus::Failed => BackfillStatus::Failed,
            JobStatus::Cancelled => BackfillStatus::Cancelled,
            JobStatus::Stopped => BackfillStatus::Stopped,
        })
    }
}

/// The internal gRPC API, served on its own port until [`Self::stop`].
pub(super) struct InternalRpcServer {
    tasks: TaskTracker,
    stop: CancellationToken,
    /// Keeps the certificate expiry gauge reporting for the process's life.
    _certificate_expiry: macro_rpc::tls::CertificateExpiry,
}

impl InternalRpcServer {
    /// Start the mTLS backfill RPC listener unconditionally. Missing or invalid
    /// `INTERNAL_RPC_*` credentials or a port conflict fail startup.
    pub(super) async fn start(state: &ApiContext, stop: CancellationToken) -> anyhow::Result<Self> {
        let endpoint = SearchProcessingServiceRpcUrl::new_for_environment(state.config.environment)
            .context("failed to resolve search processing RPC endpoint URL")?;
        let port = endpoint
            .parse_url()
            .context("invalid search processing RPC endpoint URL")?
            .port()
            .context("search processing RPC endpoint must specify a port")?;
        let credentials = Config::load_internal_rpc_credentials()?;
        let certificate_expiry =
            macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)
                .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
        let tls = macro_rpc::tls::server_config(
            &credentials.ca_bundle_pem,
            &credentials.certificate_pem,
            &credentials.private_key_pem,
        )
        .context("INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY and INTERNAL_RPC_CA_BUNDLE do not make a TLS configuration")?;

        let settings = ServerSettings {
            max_connection_age: Some(INTERNAL_RPC_MAX_CONNECTION_AGE),
            max_connection_age_grace: INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE,
            ..Default::default()
        };
        let tasks = TaskTracker::new();
        let adapter = Arc::new(BackfillRpc {
            service: state.backfill_service.clone(),
            jobs: state.backfill_jobs.clone(),
            tasks: tasks.clone(),
        });
        let server =
            search_processing_rpc::server::add_service(ServerBuilder::new(settings), adapter)
                .build()
                .await
                .context("failed to build the internal gRPC server")?;
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
            .await
            .with_context(|| format!("failed to bind the internal gRPC port {port}"))?;
        tracing::info!(port, "internal gRPC API listening");

        tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
        tasks.close();
        Ok(Self {
            tasks,
            stop,
            _certificate_expiry: certificate_expiry,
        })
    }

    /// Stop accepting and wait (bounded) for calls in flight to drain.
    pub(super) async fn stop(self) {
        self.stop.cancel();
        if tokio::time::timeout(INTERNAL_RPC_DRAIN_TIMEOUT, self.tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                timeout_seconds = INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for internal gRPC listener to drain"
            );
        }
    }
}
