//! Which transport a fleet uses: REST until its agent advertises gRPC
//! (`grpcPort` in `GET /v1/host`), gRPC while it does, REST again once it
//! stops.

use std::sync::Arc;

use firecracker_host_api::{
    Action, Computer as AgentComputer, ComputerResources as AgentResources, ComputerRole,
    CreateComputer as AgentCreate, EnrollmentGeneration, ErrorResponse, GoldenImage, GoldenKey,
    HostInfo, HostLimits as AgentLimits, PairingId as AgentPairingId, PowerState as AgentPower,
    ReplaceSystemDisk, SetEnrollment as AgentSetEnrollment, StageImage, StagedImage,
};
use firecracker_host_rpc::{ExecInputStream, ExecOutputStream};
use macro_rpc::server::{ServerBuilder, ServerSettings};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::*;

/// The gRPC side of the agent: one computer, so a listing says which
/// transport answered it (the REST side lists none).
struct GrpcAgent;

fn not_here() -> ErrorResponse {
    ErrorResponse {
        code: ErrorCode::Internal,
        message: "not in this test".to_owned(),
    }
}

impl firecracker_host_rpc::HostControl for GrpcAgent {
    type Error = ErrorResponse;

    async fn host(&self) -> Result<HostInfo, ErrorResponse> {
        Ok(HostInfo {
            name: "microvm-1".to_owned(),
            firecracker_version: "v1.18.0".to_owned(),
            agent_version: None,
            limits: None,
            cpus: 32,
            memory_total_bytes: 1 << 37,
            memory_available_bytes: 1 << 36,
            guest_resident_memory_bytes: 0,
            ksm_shared_bytes: 0,
            network_slots: firecracker_host_api::NetworkSlots {
                total: 128,
                free: 128,
            },
            images: vec![],
            goldens: vec![],
            move_address: None,
            grpc_port: None,
        })
    }

    async fn set_host_limits(&self, _limits: AgentLimits) -> Result<(), ErrorResponse> {
        Err(not_here())
    }

    async fn goldens(&self) -> Result<Vec<GoldenImage>, ErrorResponse> {
        Err(not_here())
    }

    async fn build_golden(&self, _key: GoldenKey) -> Result<GoldenImage, ErrorResponse> {
        Err(not_here())
    }

    async fn images(&self) -> Result<Vec<StagedImage>, ErrorResponse> {
        Err(not_here())
    }

    async fn stage_image(&self, _request: StageImage) -> Result<StagedImage, ErrorResponse> {
        Err(not_here())
    }

    async fn computers(&self) -> Result<Vec<AgentComputer>, ErrorResponse> {
        Ok(vec![AgentComputer {
            computer_id: COMPUTER_ID,
            control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
            generation: EnrollmentGeneration::new(1),
            pairing_id: AgentPairingId::new_from_uuid(Uuid::from_u128(1)),
            image: GuestImage::try_new("macro-box/2026-11-17").unwrap(),
            previous_image: None,
            role: ComputerRole::Person,
            resources: AgentResources {
                vcpus: 4,
                memory_mib: 8192,
                root_disk_gib: 32,
                home_disk_gib: 68,
            },
            state: AgentPower::Running,
            enrollment_present: false,
            created_at: "2026-11-17T12:00:00Z".parse().unwrap(),
            usage: None,
            restore_pending: false,
            last_launch: None,
        }])
    }

    async fn computer(&self, _computer_id: ComputerId) -> Result<AgentComputer, ErrorResponse> {
        Err(not_here())
    }

    async fn create(
        &self,
        _computer_id: ComputerId,
        _request: AgentCreate,
    ) -> Result<AgentComputer, ErrorResponse> {
        Err(not_here())
    }

    async fn destroy(&self, _computer_id: ComputerId) -> Result<(), ErrorResponse> {
        Err(not_here())
    }

    async fn set_enrollment(
        &self,
        _computer_id: ComputerId,
        _request: AgentSetEnrollment,
    ) -> Result<AgentComputer, ErrorResponse> {
        Err(not_here())
    }

    async fn clear_enrollment(&self, _computer_id: ComputerId) -> Result<(), ErrorResponse> {
        Err(not_here())
    }

    async fn power(
        &self,
        _computer_id: ComputerId,
        _action: Action,
    ) -> Result<AgentComputer, ErrorResponse> {
        Err(not_here())
    }

    async fn replace_system_disk(
        &self,
        _computer_id: ComputerId,
        _request: ReplaceSystemDisk,
    ) -> Result<AgentComputer, ErrorResponse> {
        Err(not_here())
    }

    async fn exec(
        &self,
        _computer_id: ComputerId,
        _request: ExecRequest,
        _input: ExecInputStream,
        _deadline: Option<tokio::time::Instant>,
    ) -> Result<ExecOutputStream<ErrorResponse>, ErrorResponse> {
        Err(not_here())
    }
}

/// A plain HTTP/2 gRPC listener for [`GrpcAgent`]; its port.
async fn serve_grpc(tasks: &TaskTracker, shutdown: &CancellationToken) -> u16 {
    let server = firecracker_host_rpc::server::add_control(
        ServerBuilder::new(ServerSettings::default()),
        Arc::new(GrpcAgent),
    )
    .build()
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let connections = tasks.clone();
    let shutdown = shutdown.clone();
    tasks.spawn(async move {
        loop {
            let stream = tokio::select! {
                () = shutdown.cancelled() => return,
                accepted = listener.accept() => accepted.unwrap().0,
            };
            let server = server.clone();
            let tasks = connections.clone();
            let shutdown = shutdown.clone();
            connections
                .spawn(async move { server.serve_connection(stream, tasks, shutdown).await });
        }
    });
    port
}

async fn agent_advertises(server: &MockServer, grpc_port: Option<u16>) {
    server.reset().await;
    Mock::given(method("GET"))
        .and(path("/v1/host"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "name": "microvm-1",
            "firecrackerVersion": "v1.18.0",
            "cpus": 32,
            "memoryTotalBytes": 1u64 << 37,
            "memoryAvailableBytes": 1u64 << 36,
            "guestResidentMemoryBytes": 0,
            "ksmSharedBytes": 0,
            "networkSlots": {"total": 128, "free": 128},
            "images": [],
            "goldens": [],
            "grpcPort": grpc_port
        })))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/computers"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_fleet_uses_grpc_exactly_while_its_agent_advertises_it() {
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let grpc_port = serve_grpc(&tasks, &shutdown).await;
    let server = MockServer::start().await;
    let fleet = fleet(&server);

    agent_advertises(&server, None).await;
    let before_discovery = fleet.instances().await.unwrap();
    fleet.host().await.unwrap();
    let without_grpc = fleet.instances().await.unwrap();

    agent_advertises(&server, Some(grpc_port)).await;
    fleet.host().await.unwrap();
    let with_grpc = fleet.instances().await.unwrap();

    agent_advertises(&server, None).await;
    fleet.memory().await.unwrap();
    let rolled_back = fleet.instances().await.unwrap();

    assert!(before_discovery.is_empty(), "REST until the agent is asked");
    assert!(without_grpc.is_empty(), "REST while gRPC is not advertised");
    assert_eq!(
        with_grpc
            .iter()
            .map(|instance| instance.computer_id)
            .collect::<Vec<_>>(),
        vec![COMPUTER_ID],
        "gRPC once advertised"
    );
    assert!(
        rolled_back.is_empty(),
        "REST again once no longer advertised"
    );
}

#[tokio::test]
async fn an_advertised_port_that_does_not_answer_keeps_the_fleet_on_rest() {
    // A port nothing listens on: bound, then released.
    let closed_port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let server = MockServer::start().await;
    let fleet = fleet(&server);
    agent_advertises(&server, Some(closed_port)).await;

    fleet.host().await.unwrap();
    let listed = fleet.instances().await.unwrap();

    assert!(listed.is_empty(), "still REST");
}

#[tokio::test]
async fn a_failing_grpc_call_fails_rather_than_falling_back_to_rest() {
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let grpc_port = serve_grpc(&tasks, &shutdown).await;
    let server = MockServer::start().await;
    let fleet = fleet(&server);
    agent_advertises(&server, Some(grpc_port)).await;
    fleet.host().await.unwrap();

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
    let error = fleet.instances().await.unwrap_err();

    assert!(
        matches!(
            error,
            FirecrackerFleetError::Client(firecracker_host_rpc::EitherError::Right(_))
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_grpc_port_that_stops_answering_is_dropped_after_three_rechecks() {
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let grpc_port = serve_grpc(&tasks, &shutdown).await;
    let server = MockServer::start().await;
    let fleet = fleet(&server);
    agent_advertises(&server, Some(grpc_port)).await;
    fleet.host().await.unwrap();
    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    fleet.host().await.unwrap();
    fleet.host().await.unwrap();
    let after_two = fleet.instances().await;
    fleet.host().await.unwrap();
    let after_three = fleet.instances().await.unwrap();

    assert!(after_two.is_err(), "still gRPC after two failed re-checks");
    assert!(after_three.is_empty(), "REST after the third");
}
