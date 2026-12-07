use std::sync::Arc;

use hyper_util::rt::TokioIo;
use macro_rpc::error::error_code;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use proptest::prelude::*;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::transport::{Channel, Endpoint};
use uuid::Uuid;

use crate::client::SearchProcessingRpcClient;
use crate::generated as proto;
use crate::{
    BackfillError, BackfillErrors, BackfillStatus, Backfills, ChannelBackfill, DeletionFilter,
    JobId,
};

const CHANNEL: Uuid = Uuid::from_u128(0x8000_4000_1234_0000);
const ALLOWED: &str = "spiffe://macro.com/dev/slack-import-worker";

struct FakeBackfills;

impl Backfills for FakeBackfills {
    type Error = BackfillError;

    async fn start_channel_backfill(
        &self,
        request: ChannelBackfill,
    ) -> Result<JobId, BackfillError> {
        assert_eq!(request.channels.into_ids(), [CHANNEL]);
        assert_eq!(request.deletion_filter, DeletionFilter::Any);
        Ok(CHANNEL.try_into().unwrap())
    }

    async fn get_backfill_status(&self, job: JobId) -> Result<BackfillStatus, BackfillError> {
        if job.into_uuid() == CHANNEL {
            Ok(BackfillStatus::Completed)
        } else {
            Err(BackfillError::JobNotFound)
        }
    }
}

async fn connect(identity: Option<&str>) -> Channel {
    let server = crate::server::add_service(
        ServerBuilder::new(ServerSettings::default()),
        Arc::new(FakeBackfills),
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
    Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap()
}

fn request() -> ChannelBackfill {
    ChannelBackfill {
        channels: vec![CHANNEL].try_into().unwrap(),
        deletion_filter: DeletionFilter::Any,
    }
}

#[tokio::test]
async fn authorized_worker_submits_and_reads_progress_through_the_registry_port() {
    let client = SearchProcessingRpcClient::over_channel(connect(Some(ALLOWED)).await);
    let job = client.start_channel_backfill(request()).await.unwrap();
    assert_eq!(job.into_uuid(), CHANNEL);
    assert_eq!(
        client.get_backfill_status(job).await.unwrap(),
        BackfillStatus::Completed
    );
    let missing = Uuid::from_u128(2).try_into().unwrap();
    assert_eq!(
        client
            .get_backfill_status(missing)
            .await
            .unwrap_err()
            .code(),
        Some(BackfillError::JobNotFound)
    );
}

#[tokio::test]
async fn both_methods_refuse_absent_or_unlisted_service_identity() {
    for identity in [
        None,
        Some("spiffe://macro.com/dev/document-storage-service"),
        Some("spiffe://macro.com/dev/slack-import-worker/extra"),
    ] {
        let client = SearchProcessingRpcClient::over_channel(connect(identity).await);
        let start = client.start_channel_backfill(request()).await.unwrap_err();
        let status = client
            .get_backfill_status(CHANNEL.try_into().unwrap())
            .await
            .unwrap_err();
        assert_eq!(start.grpc_code(), tonic::Code::PermissionDenied);
        assert_eq!(status.grpc_code(), tonic::Code::PermissionDenied);
    }
}

#[tokio::test]
async fn both_methods_refuse_malformed_input_before_admitting_work() {
    let channel = connect(Some(ALLOWED)).await;
    let mut raw = proto::backfills_client::BackfillsClient::new(channel);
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
            .get_backfill_status(proto::GetBackfillStatusRequest { job_id })
            .await
            .unwrap_err();
        assert_eq!(error.code(), tonic::Code::InvalidArgument);
        assert_eq!(
            error_code::<BackfillErrors>(&error),
            Some(BackfillError::InvalidRequest)
        );
    }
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
        prop_assert_eq!(JobId::try_from(proto::GetBackfillStatusRequest::from(job)).unwrap(), job);
        prop_assert_eq!(<(JobId, BackfillStatus)>::try_from(proto::GetBackfillStatusResponse::from((job, status))).unwrap(), (job, status));
    }
}
