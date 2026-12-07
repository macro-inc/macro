//! Compose the private listener with the same jobs and orchestrator as HTTP.

use std::{sync::Arc, time::Duration};

use anyhow::Context as _;
use macro_rpc::server::{ServerBuilder, ServerSettings};
use search_processing_rpc::{BackfillError, BackfillStatus, Backfills, ChannelBackfill, JobId};
use tokio::net::TcpListener;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument as _;

use crate::{
    BackfillServiceImpl,
    api::context::ApiContext,
    domain::{
        jobs::{BackfillJobs, JobStatus},
        models::{ChannelBackfillRequest, DeletionFilter},
        service::BackfillService as _,
    },
};

const PORT: u16 = 8446;

struct BackfillRpc {
    service: Arc<BackfillServiceImpl>,
    jobs: BackfillJobs,
    tasks: TaskTracker,
}

impl Backfills for BackfillRpc {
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

    async fn get_backfill_status(&self, job: JobId) -> Result<BackfillStatus, BackfillError> {
        let id = job.into_uuid();
        let snapshot = self.jobs.snapshot(&id.to_string().into())
            .await
            .inspect_err(|error| tracing::error!(job_id = %id, ?error, "failed to read backfill job snapshot"))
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

/// Owns the tracker and expiry gauge until the listener drains.
pub(super) struct Listener {
    tasks: TaskTracker,
    _certificate_expiry: macro_rpc::tls::CertificateExpiry,
}

impl Listener {
    pub(super) async fn start(state: &ApiContext, stop: CancellationToken) -> anyhow::Result<Self> {
        let config = &state.config;
        let leaf = config
            .internal_rpc_certificate
            .as_ref()
            .context("missing INTERNAL_RPC_CERTIFICATE")?
            .as_ref();
        let key = config
            .internal_rpc_private_key
            .as_ref()
            .context("missing INTERNAL_RPC_PRIVATE_KEY")?
            .as_ref();
        let ca = config
            .internal_rpc_ca_bundle
            .as_ref()
            .context("missing INTERNAL_RPC_CA_BUNDLE")?
            .as_ref();
        let certificate_expiry = macro_rpc::tls::report_certificate_expiry(leaf)
            .context("invalid internal RPC certificate")?;
        let tls = macro_rpc::tls::server_config(ca, leaf, key)
            .context("invalid internal RPC TLS configuration")?;
        let builder = ServerBuilder::new(ServerSettings {
            max_connection_age: Some(Duration::from_secs(300)),
            ..Default::default()
        });
        let tasks = TaskTracker::new();
        let adapter = Arc::new(BackfillRpc {
            service: state.backfill_service.clone(),
            jobs: state.backfill_jobs.clone(),
            tasks: tasks.clone(),
        });
        let server = search_processing_rpc::server::add_service(builder, adapter)
            .build()
            .await
            .context("failed to build search processing RPC server")?;
        let listener = TcpListener::bind(("0.0.0.0", PORT))
            .await
            .context("failed to bind search processing RPC listener")?;
        tracing::info!(port = PORT, "search processing RPC listening");

        tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop));
        tasks.close();
        Ok(Self {
            tasks,
            _certificate_expiry: certificate_expiry,
        })
    }

    pub(super) async fn drain(self) {
        if tokio::time::timeout(Duration::from_secs(5), self.tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!("timed out waiting for search processing RPC calls to drain");
        }
    }
}
