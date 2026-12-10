use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hyper_util::rt::TokioIo;
use macro_rpc::error::{RpcError, error_code};
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use proptest::prelude::*;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::transport::{Channel, Endpoint};
use uuid::Uuid;

use crate::client::SearchProcessingRpcClient;
use crate::generated as proto;
use crate::{
    Backfill, BackfillError, BackfillErrors, BackfillStatus, ChannelBackfill, DeletionFilter, JobId,
};

const CHANNEL: Uuid = Uuid::from_u128(0x8000_4000_1234_0000);
const ALLOWED: &str = "spiffe://macro.com/dev/slack-import-worker";

struct FakeBackfill {
    calls: AtomicUsize,
}

impl FakeBackfill {
    fn new() -> Self {
        Self {
            calls: AtomicUsize::new(0),
        }
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Backfill for FakeBackfill {
    type Error = BackfillError;

    async fn start_channel_backfill(
        &self,
        request: ChannelBackfill,
    ) -> Result<JobId, BackfillError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(request.channels.into_ids(), [CHANNEL]);
        assert_eq!(request.deletion_filter, DeletionFilter::Any);
        Ok(CHANNEL.try_into().unwrap())
    }

    async fn get_backfill_job(&self, job: JobId) -> Result<BackfillStatus, BackfillError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if job.into_uuid() == CHANNEL {
            Ok(BackfillStatus::Completed)
        } else {
            Err(BackfillError::JobNotFound)
        }
    }
}

async fn connect(identity: Option<&str>) -> (Channel, Arc<FakeBackfill>) {
    let backend = Arc::new(FakeBackfill::new());
    let server = crate::server::add_service(
        ServerBuilder::new(ServerSettings::default()),
        backend.clone(),
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let peer = identity.map(|identity| PeerIdentity::new(identity.to_owned()));
    tokio::spawn(async move {
        server
            .serve_connection_from(
                server_io,
                peer,
                TaskTracker::new(),
                CancellationToken::new(),
            )
            .await;
    });

    let mut client_io = Some(client_io);
    let channel = Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    (channel, backend)
}

fn request() -> ChannelBackfill {
    ChannelBackfill {
        channels: vec![CHANNEL].try_into().unwrap(),
        deletion_filter: DeletionFilter::Any,
    }
}

#[tokio::test]
async fn authorized_worker_submits_and_reads_progress_over_duplex() {
    let (channel, backend) = connect(Some(ALLOWED)).await;
    let client = SearchProcessingRpcClient::over_channel(channel);
    let job = client.start_channel_backfill(request()).await.unwrap();
    assert_eq!(job.into_uuid(), CHANNEL);
    assert_eq!(
        client.get_backfill_job(job).await.unwrap(),
        BackfillStatus::Completed
    );
    let missing = Uuid::from_u128(2).try_into().unwrap();
    assert_eq!(
        client.get_backfill_job(missing).await.unwrap_err().code(),
        Some(BackfillError::JobNotFound)
    );
    assert_eq!(backend.call_count(), 3);
}

#[tokio::test]
async fn both_methods_deny_absent_or_unlisted_spiffe_before_handler_runs() {
    for identity in [
        None,
        Some("spiffe://macro.com/dev/document-storage-service"),
        Some("spiffe://macro.com/dev/slack-import-worker/extra"),
    ] {
        let (channel, backend) = connect(identity).await;
        let client = SearchProcessingRpcClient::over_channel(channel);
        let start = client.start_channel_backfill(request()).await.unwrap_err();
        let status = client
            .get_backfill_job(CHANNEL.try_into().unwrap())
            .await
            .unwrap_err();
        for error in [start, status] {
            assert_eq!(error.grpc_code(), tonic::Code::PermissionDenied);
            assert!(
                matches!(
                    error,
                    RpcError::Status {
                        code: tonic::Code::PermissionDenied,
                        ..
                    }
                ),
                "unauthorized peer must receive bare PERMISSION_DENIED with no domain ErrorInfo, got {error:?}"
            );
        }
        assert_eq!(
            backend.call_count(),
            0,
            "policy must reject before handler runs for {identity:?}"
        );
    }
}

#[tokio::test]
async fn both_methods_refuse_malformed_input_before_admitting_work() {
    let (channel, backend) = connect(Some(ALLOWED)).await;
    let mut raw = proto::backfill_client::BackfillClient::new(channel);
    for (channel_ids, deletion_filter) in [
        (vec![], 1),
        (vec![Uuid::nil().to_string()], 1),
        (vec![CHANNEL.to_string(); 51], 1),
        (vec![String::from("invalid")], 1),
        (vec![CHANNEL.to_string()], 0),
        (vec![CHANNEL.to_string()], 999),
    ] {
        let error = raw
            .start_channel_backfill(proto::StartChannelBackfillRequest {
                channel_ids,
                deletion_filter,
            })
            .await
            .unwrap_err();
        assert_eq!(error.code(), tonic::Code::InvalidArgument);
        assert_eq!(
            error_code::<BackfillErrors>(&error),
            Some(BackfillError::InvalidRequest)
        );
    }
    for job_id in [
        None,
        Some(String::from("bad")),
        Some(Uuid::max().to_string()),
    ] {
        let error = raw
            .get_backfill_job(proto::GetBackfillJobRequest { job_id })
            .await
            .unwrap_err();
        assert_eq!(error.code(), tonic::Code::InvalidArgument);
        assert_eq!(
            error_code::<BackfillErrors>(&error),
            Some(BackfillError::InvalidRequest)
        );
    }
    assert_eq!(backend.call_count(), 0);
}

#[test]
fn response_refusals_catch_missing_or_unspecified_wire_fields() {
    assert!(JobId::try_from(proto::StartChannelBackfillResponse { job_id: None }).is_err());
    assert!(
        JobId::try_from(proto::StartChannelBackfillResponse {
            job_id: Some(Uuid::nil().to_string()),
        })
        .is_err()
    );
    assert!(
        <(JobId, BackfillStatus)>::try_from(proto::GetBackfillJobResponse {
            job_id: None,
            status: proto::BackfillStatus::Running.into(),
        })
        .is_err()
    );
    assert!(
        <(JobId, BackfillStatus)>::try_from(proto::GetBackfillJobResponse {
            job_id: Some(CHANNEL.to_string()),
            status: proto::BackfillStatus::Unspecified.into(),
        })
        .is_err()
    );
}

proptest! {
    #[test]
    fn request_and_status_round_trip(
        ids in prop::collection::vec(1..u128::MAX, 1..=50),
        job in 1..u128::MAX,
        filter in prop_oneof![Just(DeletionFilter::Any), Just(DeletionFilter::Active), Just(DeletionFilter::Deleted)],
        status in prop_oneof![Just(BackfillStatus::Running), Just(BackfillStatus::Completed), Just(BackfillStatus::Failed), Just(BackfillStatus::Cancelled), Just(BackfillStatus::Stopped)],
    ) {
        let backfill = ChannelBackfill {
            channels: ids.into_iter().map(Uuid::from_u128).collect::<Vec<_>>().try_into().unwrap(),
            deletion_filter: filter,
        };
        let job = JobId::try_from(Uuid::from_u128(job)).unwrap();
        prop_assert_eq!(ChannelBackfill::try_from(proto::StartChannelBackfillRequest::from(backfill.clone())).unwrap(), backfill);
        prop_assert_eq!(JobId::try_from(proto::StartChannelBackfillResponse::from(job)).unwrap(), job);
        prop_assert_eq!(JobId::try_from(proto::GetBackfillJobRequest::from(job)).unwrap(), job);
        prop_assert_eq!(<(JobId, BackfillStatus)>::try_from(proto::GetBackfillJobResponse::from((job, status))).unwrap(), (job, status));
    }
}
