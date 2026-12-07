//! The SDK client against the real server stack (`macro_rpc`'s server:
//! health, reflection, deadlines, compression, limits, tracing) over an
//! in-memory connection, backed by a fake host. Every call is checked to
//! answer over the wire what the fake answers directly: the client and the
//! adapters keep the contract.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use firecracker_host_api::exec::ExecRequest;
use firecracker_host_api::moves::{
    AdoptComputer, ExpectMove, MoveHolding, MoveTicket, Replicate, Replication, ReplicationState,
};
use firecracker_host_api::{
    Action, Computer, ComputerId, ComputerResources, ComputerRole, ControlPlaneId, CreateComputer,
    EnrollmentDocument, EnrollmentGeneration, ErrorCode, ErrorResponse, GoldenImage, GoldenKey,
    GoldenState, GoldenUsage, GuestImage, HostInfo, HostLimits, ImageState, NetworkSlots,
    PairingId, PowerState, ReplaceSystemDisk, SetEnrollment, StageImage, StagedImage,
};
use futures::StreamExt;
use hyper_util::rt::TokioIo;
use macro_rpc::error::RpcError;
use macro_rpc::server::{ServerBuilder, ServerSettings};
use pretty_assertions::assert_eq;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::client::HostRpcClient;
use crate::service::{
    ExecInput, ExecInputStream, ExecOutput, ExecOutputStream, HostControl, HostMoves,
};

const KNOWN: &str = "0195f1a2-0000-7000-8000-000000000001";
const UNKNOWN: &str = "0195f1a2-0000-7000-8000-00000000dead";
/// A computer whose reads never answer.
const STUCK: &str = "0195f1a2-0000-7000-8000-0000000051ee";
/// A program the fake never ends.
const FOREVER: &str = "sleep-forever";

fn computer_id(value: &str) -> ComputerId {
    ComputerId::parse_uuid_str(value).unwrap()
}

fn image() -> GuestImage {
    GuestImage::try_new("macro-box/2026-11-24").unwrap()
}

fn computer(state: PowerState) -> Computer {
    Computer {
        computer_id: computer_id(KNOWN),
        control_plane_id: ControlPlaneId::try_new("test").unwrap(),
        generation: EnrollmentGeneration::new(1),
        pairing_id: Some(
            PairingId::parse_uuid_str("0195f1a2-0000-7000-8000-000000000002").unwrap(),
        ),
        image: image(),
        previous_image: None,
        role: ComputerRole::Person,
        resources: ComputerResources {
            vcpus: 2,
            memory_mib: 2048,
            root_disk_gib: 20,
            home_disk_gib: 10,
        },
        state,
        enrollment_present: true,
        created_at: "2026-11-17T12:00:00Z".parse().unwrap(),
        usage: None,
        restore_pending: false,
        last_launch: None,
    }
}

fn not_found(computer_id: ComputerId) -> ErrorResponse {
    ErrorResponse {
        code: ErrorCode::NotFound,
        message: format!("computer {computer_id} does not exist on this host"),
    }
}

fn holding() -> MoveHolding {
    MoveHolding {
        computer_id: computer_id(KNOWN),
        live: false,
        staged: true,
        snapshots: vec!["move-1".to_owned()],
    }
}

fn replication(state: ReplicationState) -> Replication {
    Replication {
        state,
        released: false,
        snapshot: Some("move-1".to_owned()),
        incremental_from: None,
        bytes: 4096,
        started_at: Some("2026-11-30T10:00:00Z".parse().unwrap()),
        finished_at: None,
    }
}

/// One running computer, [`KNOWN`]. Exec echoes stdin to stdout and exits
/// 0 at close-stdin, except [`FOREVER`], which never ends.
#[derive(Default)]
struct FakeHost {
    /// Resolves once the [`FOREVER`] program's output is dropped: killed.
    killed: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    /// Every key `BuildGolden` received.
    golden_builds: Mutex<Vec<GoldenKey>>,
    /// What `BuildGolden` answers the golden is; `Building` when unset.
    golden_answer: Mutex<Option<GoldenState>>,
}

impl HostControl for FakeHost {
    type Error = ErrorResponse;

    async fn host(&self) -> Result<HostInfo, ErrorResponse> {
        Ok(HostInfo {
            name: "fake".to_owned(),
            firecracker_version: "v1.18.0".to_owned(),
            agent_version: None,
            limits: None,
            cpus: 8,
            memory_total_bytes: 1 << 34,
            memory_available_bytes: 1 << 33,
            guest_resident_memory_bytes: 0,
            ksm_shared_bytes: 0,
            network_slots: NetworkSlots { total: 4, free: 3 },
            images: vec![image()],
            goldens: vec![],
            move_address: None,
        })
    }

    async fn set_host_limits(&self, limits: HostLimits) -> Result<(), ErrorResponse> {
        if limits.home_disk_gib.is_empty() {
            return Err(ErrorResponse {
                code: ErrorCode::InvalidRequest,
                message: "no /home sizes".to_owned(),
            });
        }
        Ok(())
    }

    async fn goldens(&self) -> Result<Vec<GoldenImage>, ErrorResponse> {
        Ok(vec![GoldenImage {
            key: GoldenKey {
                image: image(),
                vcpus: 2,
                memory_mib: 2048,
            },
            state: GoldenState::Ready {
                created_at: "2026-11-24T08:00:00Z".parse().unwrap(),
            },
        }])
    }

    async fn build_golden(&self, key: GoldenKey) -> Result<GoldenImage, ErrorResponse> {
        self.golden_builds.lock().unwrap().push(key.clone());
        let state = self
            .golden_answer
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(GoldenState::Building);
        Ok(GoldenImage { key, state })
    }

    async fn golden_usage(&self) -> Result<Vec<GoldenUsage>, ErrorResponse> {
        Ok(vec![GoldenUsage {
            key: GoldenKey {
                image: image(),
                vcpus: 2,
                memory_mib: 2048,
            },
            state: GoldenState::Ready {
                created_at: "2026-11-24T08:00:00Z".parse().unwrap(),
            },
            clones: 1,
            computers: 2,
        }])
    }

    /// The 2048 MiB golden is in use; any other is deleted (or absent).
    async fn delete_golden(&self, key: GoldenKey) -> Result<(), ErrorResponse> {
        if key.memory_mib == 2048 {
            return Err(ErrorResponse {
                code: ErrorCode::GoldenInUse,
                message: format!("golden {} is in use", key.image),
            });
        }
        Ok(())
    }

    async fn images(&self) -> Result<Vec<StagedImage>, ErrorResponse> {
        Ok(vec![StagedImage {
            image: image(),
            state: ImageState::Ready { files: None },
        }])
    }

    async fn stage_image(&self, request: StageImage) -> Result<StagedImage, ErrorResponse> {
        Ok(StagedImage {
            image: request.image,
            state: ImageState::Staging,
        })
    }

    async fn computers(&self) -> Result<Vec<Computer>, ErrorResponse> {
        Ok(vec![computer(PowerState::Running)])
    }

    async fn computer(&self, computer_id: ComputerId) -> Result<Computer, ErrorResponse> {
        if computer_id == self::computer_id(STUCK) {
            std::future::pending::<()>().await;
        }
        if computer_id != self::computer_id(KNOWN) {
            return Err(not_found(computer_id));
        }
        Ok(computer(PowerState::Running))
    }

    async fn create(
        &self,
        _computer_id: ComputerId,
        request: CreateComputer,
    ) -> Result<Computer, ErrorResponse> {
        Ok(Computer {
            resources: request.resources,
            role: request.role,
            ..computer(PowerState::Running)
        })
    }

    async fn destroy(&self, _computer_id: ComputerId) -> Result<(), ErrorResponse> {
        Ok(())
    }

    async fn set_enrollment(
        &self,
        computer_id: ComputerId,
        request: SetEnrollment,
    ) -> Result<Computer, ErrorResponse> {
        if request.generation != EnrollmentGeneration::new(1) {
            return Err(ErrorResponse {
                code: ErrorCode::GenerationMismatch,
                message: format!("computer {computer_id} is of another generation"),
            });
        }
        Ok(Computer {
            pairing_id: request.pairing_id,
            ..computer(PowerState::Running)
        })
    }

    async fn clear_enrollment(&self, _computer_id: ComputerId) -> Result<(), ErrorResponse> {
        Ok(())
    }

    async fn power(
        &self,
        computer_id: ComputerId,
        action: Action,
    ) -> Result<Computer, ErrorResponse> {
        if computer_id != self::computer_id(KNOWN) {
            return Err(not_found(computer_id));
        }
        let state = match action {
            Action::Stop => PowerState::Stopped,
            Action::Freeze => PowerState::Paused,
            Action::Hibernate => PowerState::Hibernated,
            Action::Start | Action::Restart | Action::Unfreeze => PowerState::Running,
        };
        Ok(computer(state))
    }

    async fn replace_system_disk(
        &self,
        _computer_id: ComputerId,
        request: ReplaceSystemDisk,
    ) -> Result<Computer, ErrorResponse> {
        Ok(Computer {
            image: request.image,
            previous_image: Some(image()),
            ..computer(PowerState::Running)
        })
    }

    async fn exec(
        &self,
        computer_id: ComputerId,
        request: ExecRequest,
        input: ExecInputStream,
        _deadline: Option<Instant>,
    ) -> Result<ExecOutputStream<ErrorResponse>, ErrorResponse> {
        if computer_id != self::computer_id(KNOWN) {
            return Err(not_found(computer_id));
        }
        if request.argv == [FOREVER] {
            let (running, killed) = tokio::sync::oneshot::channel::<()>();
            *self.killed.lock().unwrap() = Some(killed);
            // It reads its input and writes nothing, ever. The output holds
            // `running`: dropping it is killing the program.
            return Ok(input
                .filter_map(|_| std::future::ready(None))
                .chain(futures::stream::pending())
                .map(move |frame: Result<ExecOutput, ErrorResponse>| {
                    let _running = &running;
                    frame
                })
                .boxed());
        }
        Ok(input
            .map(|input| {
                Ok(match input {
                    ExecInput::Stdin(bytes) => ExecOutput::Stdout(bytes),
                    ExecInput::CloseStdin => ExecOutput::Exited(0),
                })
            })
            .boxed())
    }
}

impl HostMoves for FakeHost {
    type Error = ErrorResponse;

    async fn expect_move(
        &self,
        _computer_id: ComputerId,
        _request: ExpectMove,
    ) -> Result<MoveHolding, ErrorResponse> {
        Ok(holding())
    }

    async fn move_holding(&self, _computer_id: ComputerId) -> Result<MoveHolding, ErrorResponse> {
        Ok(holding())
    }

    async fn drop_staged(&self, _computer_id: ComputerId) -> Result<(), ErrorResponse> {
        Ok(())
    }

    async fn replicate(
        &self,
        _computer_id: ComputerId,
        _request: Replicate,
    ) -> Result<Replication, ErrorResponse> {
        Ok(replication(ReplicationState::Running))
    }

    async fn replication(&self, _computer_id: ComputerId) -> Result<Replication, ErrorResponse> {
        Ok(replication(ReplicationState::Failed {
            message: "broken pipe".to_owned(),
        }))
    }

    async fn release(&self, _computer_id: ComputerId) -> Result<MoveHolding, ErrorResponse> {
        Ok(holding())
    }

    async fn adopt(
        &self,
        _computer_id: ComputerId,
        request: AdoptComputer,
    ) -> Result<Computer, ErrorResponse> {
        Ok(Computer {
            generation: request.generation,
            ..computer(PowerState::Stopped)
        })
    }
}

/// A client of `host` served with `settings` over an in-memory connection,
/// and the raw channel for calls the SDK never makes.
async fn connect(
    host: Arc<FakeHost>,
    settings: ServerSettings,
) -> (HostRpcClient, tonic::transport::Channel) {
    connect_until(
        host,
        settings,
        &TaskTracker::new(),
        &CancellationToken::new(),
    )
    .await
}

/// [`connect`], its connection a task on `tasks` that drains at `shutdown`.
async fn connect_until(
    host: Arc<FakeHost>,
    settings: ServerSettings,
    tasks: &TaskTracker,
    shutdown: &CancellationToken,
) -> (HostRpcClient, tonic::transport::Channel) {
    let server = ServerBuilder::new(settings);
    let server = crate::server::add_control(server, Arc::clone(&host));
    let server = crate::server::add_moves(server, host);
    let server = server.build().await.unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    tasks.spawn({
        let tasks = tasks.clone();
        let shutdown = shutdown.clone();
        async move { server.serve_connection(server_io, tasks, shutdown).await }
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
    (
        HostRpcClient::over_channel(channel.clone(), Duration::from_secs(5)),
        channel,
    )
}

#[tokio::test]
async fn every_control_call_answers_over_the_wire_what_the_host_answers() {
    let host = Arc::new(FakeHost::default());
    let (client, _) = connect(Arc::clone(&host), ServerSettings::default()).await;
    let known = computer_id(KNOWN);
    let create = CreateComputer {
        control_plane_id: ControlPlaneId::try_new("test").unwrap(),
        generation: EnrollmentGeneration::new(1),
        pairing_id: Some(
            PairingId::parse_uuid_str("0195f1a2-0000-7000-8000-000000000003").unwrap(),
        ),
        image: image(),
        role: ComputerRole::Agent,
        resources: ComputerResources {
            vcpus: 4,
            memory_mib: 8192,
            root_disk_gib: 32,
            home_disk_gib: 68,
        },
        enrollment: EnrollmentDocument(serde_json::json!({"deviceSecret": "s3cret"})),
        start: true,
        return_when_resumed: false,
    };
    let set = SetEnrollment {
        generation: EnrollmentGeneration::new(1),
        pairing_id: Some(
            PairingId::parse_uuid_str("0195f1a2-0000-7000-8000-000000000004").unwrap(),
        ),
        enrollment: EnrollmentDocument(serde_json::json!({})),
    };
    let limits = HostLimits::new(1 << 34, Some(1 << 32), Some(1 << 33), vec![10]).unwrap();
    let key = GoldenKey {
        image: image(),
        vcpus: 2,
        memory_mib: 2048,
    };
    let stage = StageImage {
        image: image(),
        files: vec![],
    };
    let replace = ReplaceSystemDisk {
        image: GuestImage::try_new("macro-box/2026-12-01").unwrap(),
    };

    assert_eq!(client.host().await.unwrap(), host.host().await.unwrap());
    client.set_host_limits(limits).await.unwrap();
    assert_eq!(
        client.goldens().await.unwrap(),
        host.goldens().await.unwrap()
    );
    assert_eq!(
        client.build_golden(key.clone()).await.unwrap(),
        host.build_golden(key).await.unwrap()
    );
    assert_eq!(
        client.golden_usage().await.unwrap(),
        host.golden_usage().await.unwrap()
    );
    client
        .delete_golden(GoldenKey {
            image: image(),
            vcpus: 2,
            memory_mib: 4096,
        })
        .await
        .unwrap();
    assert_eq!(client.images().await.unwrap(), host.images().await.unwrap());
    assert_eq!(
        client.stage_image(stage.clone()).await.unwrap(),
        host.stage_image(stage).await.unwrap()
    );
    assert_eq!(
        client.computers().await.unwrap(),
        host.computers().await.unwrap()
    );
    assert_eq!(
        client.computer(known).await.unwrap(),
        host.computer(known).await.unwrap()
    );
    assert_eq!(
        client.create(known, create.clone()).await.unwrap(),
        host.create(known, create).await.unwrap()
    );
    client.destroy(known).await.unwrap();
    assert_eq!(
        client.set_enrollment(known, set.clone()).await.unwrap(),
        host.set_enrollment(known, set).await.unwrap()
    );
    client.clear_enrollment(known).await.unwrap();
    for action in [
        Action::Start,
        Action::Stop,
        Action::Restart,
        Action::Freeze,
        Action::Unfreeze,
        Action::Hibernate,
    ] {
        assert_eq!(
            client.power(known, action).await.unwrap(),
            host.power(known, action).await.unwrap()
        );
    }
    assert_eq!(
        client
            .replace_system_disk(known, replace.clone())
            .await
            .unwrap(),
        host.replace_system_disk(known, replace).await.unwrap()
    );
}

#[tokio::test]
async fn every_move_call_answers_over_the_wire_what_the_host_answers() {
    let host = Arc::new(FakeHost::default());
    let (client, _) = connect(Arc::clone(&host), ServerSettings::default()).await;
    let known = computer_id(KNOWN);
    let expect = ExpectMove {
        ticket: MoveTicket::new("ticket".to_owned()),
        expires_at: "2026-12-02T00:00:00Z".parse().unwrap(),
    };
    let replicate = Replicate {
        target: "10.88.0.3:8446".to_owned(),
        ticket: MoveTicket::new("ticket".to_owned()),
    };
    let adopt = AdoptComputer {
        control_plane_id: ControlPlaneId::try_new("test").unwrap(),
        generation: EnrollmentGeneration::new(5),
    };

    assert_eq!(
        client.expect_move(known, expect.clone()).await.unwrap(),
        host.expect_move(known, expect).await.unwrap()
    );
    assert_eq!(
        client.move_holding(known).await.unwrap(),
        host.move_holding(known).await.unwrap()
    );
    client.drop_staged(known).await.unwrap();
    assert_eq!(
        client.replicate(known, replicate.clone()).await.unwrap(),
        host.replicate(known, replicate).await.unwrap()
    );
    assert_eq!(
        client.replication(known).await.unwrap(),
        host.replication(known).await.unwrap()
    );
    assert_eq!(
        client.release(known).await.unwrap(),
        host.release(known).await.unwrap()
    );
    assert_eq!(
        client.adopt(known, adopt.clone()).await.unwrap(),
        host.adopt(known, adopt).await.unwrap()
    );
}

#[tokio::test]
async fn the_hosts_error_code_reaches_the_client() {
    let (client, _) = connect(Arc::new(FakeHost::default()), ServerSettings::default()).await;
    let set = SetEnrollment {
        generation: EnrollmentGeneration::new(9),
        pairing_id: Some(
            PairingId::parse_uuid_str("0195f1a2-0000-7000-8000-000000000004").unwrap(),
        ),
        enrollment: EnrollmentDocument(serde_json::json!({})),
    };

    let missing = client.computer(computer_id(UNKNOWN)).await.unwrap_err();
    let mismatch = client
        .set_enrollment(computer_id(KNOWN), set)
        .await
        .unwrap_err();

    let in_use = client
        .delete_golden(GoldenKey {
            image: image(),
            vcpus: 2,
            memory_mib: 2048,
        })
        .await
        .unwrap_err();

    assert_eq!(missing.code(), Some(ErrorCode::NotFound));
    assert_eq!(mismatch.code(), Some(ErrorCode::GenerationMismatch));
    assert_eq!(in_use.code(), Some(ErrorCode::GoldenInUse));
}

#[tokio::test]
async fn malformed_input_is_an_invalid_request() {
    let (_, channel) = connect(Arc::new(FakeHost::default()), ServerSettings::default()).await;
    let mut raw = crate::generated::host_control_client::HostControlClient::new(channel);

    let status = raw
        .power(crate::generated::PowerRequest {
            computer_id: KNOWN.to_owned(),
            action: crate::generated::Action::Unspecified.into(),
        })
        .await
        .unwrap_err();

    assert_eq!(status.code(), tonic::Code::InvalidArgument);
    assert_eq!(
        RpcError::<crate::HostErrors>::from_status(&status, false).code(),
        Some(ErrorCode::InvalidRequest)
    );
}

#[tokio::test(start_paused = true)]
async fn a_call_past_the_clients_deadline_fails_as_such() {
    let (client, _) = connect(Arc::new(FakeHost::default()), ServerSettings::default()).await;

    let error = client
        .with_timeout(Duration::from_millis(100))
        .computer(computer_id(STUCK))
        .await
        .unwrap_err();

    assert!(matches!(error, RpcError::DeadlineExceeded), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_call_past_the_servers_cap_fails_as_a_deadline_not_a_cancel() {
    let settings = ServerSettings {
        request_timeout: Duration::from_millis(100),
        ..ServerSettings::default()
    };
    let (client, _) = connect(Arc::new(FakeHost::default()), settings).await;

    let error = client.computer(computer_id(STUCK)).await.unwrap_err();

    assert!(matches!(error, RpcError::DeadlineExceeded), "{error:?}");
}

fn exec_request(argv: &str) -> ExecRequest {
    ExecRequest {
        argv: vec![argv.to_owned()],
        uid: 1000,
        gid: 1000,
        env: Default::default(),
        cwd: "/home/macro".to_owned(),
        trace_id: None,
    }
}

#[tokio::test]
async fn exec_streams_both_ways() {
    let (client, _) = connect(Arc::new(FakeHost::default()), ServerSettings::default()).await;
    let input = futures::stream::iter([
        ExecInput::Stdin(b"hello ".to_vec()),
        ExecInput::Stdin(b"world".to_vec()),
        ExecInput::CloseStdin,
    ])
    .boxed();

    let output = client
        .exec(computer_id(KNOWN), exec_request("cat"), input, None)
        .await
        .unwrap();
    let frames: Vec<ExecOutput> = output.map(Result::unwrap).collect().await;

    assert_eq!(
        frames,
        vec![
            ExecOutput::Stdout(b"hello ".to_vec()),
            ExecOutput::Stdout(b"world".to_vec()),
            ExecOutput::Exited(0),
        ]
    );
}

#[tokio::test]
async fn exec_on_a_missing_computer_fails_before_streaming() {
    let (client, _) = connect(Arc::new(FakeHost::default()), ServerSettings::default()).await;

    let error = client
        .exec(
            computer_id(UNKNOWN),
            exec_request("true"),
            futures::stream::empty().boxed(),
            None,
        )
        .await
        .err()
        .unwrap();

    assert_eq!(error.code(), Some(ErrorCode::NotFound));
}

#[tokio::test(start_paused = true)]
async fn an_exec_deadline_bounds_the_whole_program_and_kills_it() {
    let host = Arc::new(FakeHost::default());
    let (client, _) = connect(Arc::clone(&host), ServerSettings::default()).await;
    let deadline = Instant::now() + Duration::from_secs(30);

    let output = client
        .exec(
            computer_id(KNOWN),
            exec_request(FOREVER),
            futures::stream::pending().boxed(),
            Some(deadline),
        )
        .await
        .unwrap();
    let frames: Vec<_> = output.collect().await;

    assert_eq!(frames.len(), 1);
    assert!(
        matches!(frames[0], Err(RpcError::DeadlineExceeded)),
        "{frames:?}"
    );
    assert!(Instant::now() >= deadline);
    let killed = host.killed.lock().unwrap().take().unwrap();
    assert!(killed.await.is_err(), "the program outlived its deadline");
}

#[tokio::test]
async fn health_reports_both_services_serving() {
    let (_, channel) = connect(Arc::new(FakeHost::default()), ServerSettings::default()).await;
    let mut health = tonic_health::pb::health_client::HealthClient::new(channel);

    for service in [
        crate::generated::host_control_server::SERVICE_NAME,
        crate::generated::host_moves_server::SERVICE_NAME,
    ] {
        let answer = health
            .check(tonic_health::pb::HealthCheckRequest {
                service: service.to_owned(),
            })
            .await
            .unwrap()
            .into_inner();
        assert_eq!(
            answer.status(),
            tonic_health::pb::health_check_response::ServingStatus::Serving,
            "{service}"
        );
    }
}

#[tokio::test]
async fn the_client_reads_the_readiness_the_agent_reports() {
    let server = crate::server::add_control(
        ServerBuilder::new(ServerSettings::default()),
        Arc::new(FakeHost::default()),
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    let tasks = TaskTracker::new();
    tasks.spawn({
        let server = server.clone();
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
    let client = HostRpcClient::over_channel(channel, Duration::from_secs(5));

    assert!(client.ready().await.unwrap());
    crate::server::report_ready(&server, false).await;
    assert!(!client.ready().await.unwrap());
    crate::server::report_ready(&server, true).await;
    assert!(client.ready().await.unwrap());
}

#[tokio::test]
async fn a_stopping_server_ends_a_running_exec_instead_of_waiting_for_it() {
    let host = Arc::new(FakeHost::default());
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let (client, _) = connect_until(
        Arc::clone(&host),
        ServerSettings::default(),
        &tasks,
        &shutdown,
    )
    .await;
    let mut output = client
        .exec(
            computer_id(KNOWN),
            exec_request(FOREVER),
            futures::stream::pending().boxed(),
            None,
        )
        .await
        .unwrap();

    shutdown.cancel();
    let ended = output.next().await;
    tasks.close();
    tokio::time::timeout(Duration::from_secs(10), tasks.wait())
        .await
        .expect("the connection drains once the exec has ended");

    assert!(
        matches!(ended, Some(Err(RpcError::Unavailable(_)))),
        "{ended:?}"
    );
    let killed = host.killed.lock().unwrap().take().unwrap();
    assert!(killed.await.is_err(), "the program outlived the stop");
}

#[tokio::test]
async fn exec_input_out_of_protocol_fails_the_call_and_kills_the_program() {
    let host = Arc::new(FakeHost::default());
    let (client, _) = connect(Arc::clone(&host), ServerSettings::default()).await;
    let too_large = firecracker_host_api::exec::MAX_FRAME_BYTES as usize;
    let input = futures::stream::iter([ExecInput::Stdin(vec![0; too_large])])
        .chain(futures::stream::pending())
        .boxed();

    let output = client
        .exec(computer_id(KNOWN), exec_request(FOREVER), input, None)
        .await
        .unwrap();
    let frames: Vec<_> = output.collect().await;

    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(
        frames[0].as_ref().unwrap_err().code(),
        Some(ErrorCode::InvalidRequest)
    );
    let killed = host.killed.lock().unwrap().take().unwrap();
    assert!(
        killed.await.is_err(),
        "the program outlived its refused input"
    );
}

/// A golden key as the API allows it: any image name of its alphabet, any
/// shape.
fn golden_key() -> impl proptest::strategy::Strategy<Value = GoldenKey> {
    use proptest::prelude::*;

    ("[a-z0-9._:@/-]{1,64}", any::<u8>(), any::<u32>()).prop_map(|(image, vcpus, memory_mib)| {
        GoldenKey {
            image: GuestImage::try_new(&image).unwrap(),
            vcpus,
            memory_mib,
        }
    })
}

/// Any golden state, with any time a `Timestamp` carries and any message.
fn golden_state() -> impl proptest::strategy::Strategy<Value = GoldenState> {
    use proptest::prelude::*;

    prop_oneof![
        Just(GoldenState::Building),
        (0i64..=253_402_300_799, 0u32..1_000_000_000).prop_map(|(seconds, nanos)| {
            GoldenState::Ready {
                created_at: chrono::DateTime::from_timestamp(seconds, nanos).unwrap(),
            }
        }),
        any::<String>().prop_map(|message| GoldenState::Failed { message }),
    ]
}

/// `BuildGolden` through the real client and server adapter over an
/// in-process connection: whatever typed request is sent reaches the
/// handler intact, and whatever it answers comes back intact.
#[test]
fn build_golden_carries_any_request_and_answer_intact() {
    use proptest::prelude::*;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let host = Arc::new(FakeHost::default());
    let (client, _channel) =
        runtime.block_on(connect(Arc::clone(&host), ServerSettings::default()));

    proptest!(ProptestConfig::with_cases(128), |(key in golden_key(), state in golden_state())| {
        host.golden_builds.lock().unwrap().clear();
        *host.golden_answer.lock().unwrap() = Some(state.clone());

        let answered = runtime.block_on(client.build_golden(key.clone())).unwrap();

        prop_assert_eq!(host.golden_builds.lock().unwrap().clone(), vec![key.clone()]);
        prop_assert_eq!(answered, GoldenImage { key, state });
    });
}
