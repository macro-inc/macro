//! The client/server contract test over gRPC: the SDK client against the
//! real gRPC server stack and [`GrpcHost`], over the same fake operations
//! as the REST contract test (`axum_router/test.rs`).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use firecracker_host_api::exec::ExecRequest;
use firecracker_host_api::{
    Action, ComputerRole, EnrollmentDocument, EnrollmentGeneration, ErrorCode, GoldenKey,
    GoldenState, GuestImage, HostLimits, ImageState, PairingId, PowerState, ReplaceSystemDisk,
    SetEnrollment, StageImage,
};
use firecracker_host_rpc::client::HostRpcClient;
use firecracker_host_rpc::{ExecInput, ExecOutput, HostControl};
use futures::StreamExt;
use hyper_util::rt::TokioIo;
use macro_rpc::server::{ServerBuilder, ServerSettings};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use super::GrpcHost;
use crate::inbound::axum_router::test::{FakeOperations, computer_id, create_request};

async fn connect() -> HostRpcClient {
    let host = GrpcHost::new(Arc::new(FakeOperations::default()));
    let server = firecracker_host_rpc::server::add_control(
        ServerBuilder::new(ServerSettings::default()),
        Arc::new(host),
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    let tasks = TaskTracker::new();
    tasks.spawn({
        let tasks = tasks.clone();
        async move {
            server
                .serve_connection(server_io, tasks, CancellationToken::new())
                .await
        }
    });
    let mut client_io = Some(client_io);
    let channel = tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    HostRpcClient::over_channel(channel, Duration::from_secs(5))
}

fn echo() -> ExecRequest {
    ExecRequest {
        argv: vec!["echo".to_owned()],
        uid: 0,
        gid: 0,
        env: BTreeMap::new(),
        cwd: "/".to_owned(),
        trace_id: None,
    }
}

#[tokio::test]
async fn the_client_and_the_grpc_server_agree_on_every_call() {
    let client = connect().await;

    assert_eq!(client.host().await.unwrap().name, "test-host");
    let limits = HostLimits {
        guest_memory_max_bytes: 100 << 30,
        squeeze_above_bytes: Some(70 << 30),
        squeeze_below_bytes: Some(80 << 30),
        home_disk_gib: vec![20],
    };
    client.set_host_limits(limits.clone()).await.unwrap();
    assert_eq!(client.host().await.unwrap().limits, Some(limits));
    assert_eq!(client.goldens().await.unwrap(), Vec::new());
    let golden = client
        .build_golden(GoldenKey {
            image: GuestImage::try_new("macro-box/1").unwrap(),
            vcpus: 2,
            memory_mib: 2048,
        })
        .await
        .unwrap();
    assert!(matches!(golden.state, GoldenState::Ready { .. }));
    let stage = StageImage {
        image: GuestImage::try_new("macro-box/2").unwrap(),
        files: Vec::new(),
    };
    let staged = client.stage_image(stage).await.unwrap();
    assert_eq!(staged.state, ImageState::Staging);
    assert_eq!(client.images().await.unwrap(), vec![staged]);

    let created = client
        .create(computer_id(), create_request("macro-box/1"))
        .await
        .unwrap();
    assert_eq!(created.role, ComputerRole::Agent);
    assert_eq!(client.computer(computer_id()).await.unwrap(), created);
    assert_eq!(client.computers().await.unwrap(), vec![created]);

    let stopped = client.power(computer_id(), Action::Stop).await.unwrap();
    assert_eq!(stopped.state, PowerState::Stopped);
    let refused = client
        .power(computer_id(), Action::Freeze)
        .await
        .unwrap_err();
    assert_eq!(refused.code(), Some(ErrorCode::InvalidState));
    client.power(computer_id(), Action::Start).await.unwrap();

    let replaced = client
        .replace_system_disk(
            computer_id(),
            ReplaceSystemDisk {
                image: GuestImage::try_new("macro-box/2").unwrap(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        replaced.previous_image,
        Some(GuestImage::try_new("macro-box/1").unwrap())
    );

    let pairing_id = PairingId::new_from_uuid(Uuid::from_u128(10));
    let enrolled = client
        .set_enrollment(
            computer_id(),
            SetEnrollment {
                generation: EnrollmentGeneration::new(1),
                pairing_id,
                enrollment: EnrollmentDocument(serde_json::json!({})),
            },
        )
        .await
        .unwrap();
    assert_eq!(enrolled.pairing_id, pairing_id);
    client.clear_enrollment(computer_id()).await.unwrap();
    assert!(
        !client
            .computer(computer_id())
            .await
            .unwrap()
            .enrollment_present
    );

    let output = client
        .exec(
            computer_id(),
            echo(),
            futures::stream::iter([ExecInput::CloseStdin]).boxed(),
            None,
        )
        .await
        .unwrap();
    let frames: Vec<ExecOutput> = output.map(Result::unwrap).collect().await;
    assert_eq!(
        frames,
        vec![ExecOutput::Stdout(b"hello".to_vec()), ExecOutput::Exited(0)]
    );

    client.destroy(computer_id()).await.unwrap();
    let refused = client
        .exec(
            computer_id(),
            echo(),
            futures::stream::empty().boxed(),
            None,
        )
        .await
        .err()
        .unwrap();
    assert_eq!(refused.code(), Some(ErrorCode::NotFound));
    assert_eq!(
        client.computer(computer_id()).await.unwrap_err().code(),
        Some(ErrorCode::NotFound)
    );
}
