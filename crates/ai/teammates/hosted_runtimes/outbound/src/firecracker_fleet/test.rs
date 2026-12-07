use std::sync::Mutex;

use firecracker_host_api::{
    ComputerRole, ErrorResponse, GoldenImage, GoldenKey, GoldenState as HostGoldenState,
    GoldenUsage, HostInfo, NetworkSlots, ReplaceSystemDisk, StageImage, StagedImage,
};
use firecracker_host_rpc::ExecInputStream;
use macro_rpc::server::{ServerBuilder, ServerSettings};
use macro_user_id::user_id::MacroUserIdStr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use super::*;
use hosted_runtimes_core::ids::PairingId;

mod memory;

const COMPUTER_ID: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0001));

fn config() -> FirecrackerFleetConfig {
    FirecrackerFleetConfig {
        control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
        host_name: hosted_runtimes_core::models::HostName::try_new("microvm-1").unwrap(),
    }
}

/// An agent's answer to one call: what it returns, or the code it fails with.
type Answer<T> = Option<Result<T, ErrorCode>>;

/// A host agent answering each call as scripted (an unscripted call fails
/// `internal`) and recording every call it gets. Exec always runs the
/// fixture program: it echoes stdin to stdout once stdin closes, writes
/// `oops` to stderr and exits 3.
#[derive(Default)]
struct Agent {
    host: Answer<HostInfo>,
    set_host_limits: Answer<()>,
    goldens: Answer<Vec<GoldenImage>>,
    build_golden: Answer<GoldenImage>,
    golden_usage: Answer<Vec<GoldenUsage>>,
    delete_golden: Answer<()>,
    computers: Answer<Vec<HostComputer>>,
    computer: Answer<HostComputer>,
    create: Answer<HostComputer>,
    destroy: Answer<()>,
    set_enrollment: Answer<HostComputer>,
    clear_enrollment: Answer<()>,
    power: Answer<HostComputer>,
    calls: Mutex<Vec<Call>>,
}

/// A call the agent got, with what it was sent.
#[derive(Debug, Clone, PartialEq)]
enum Call {
    Host,
    SetHostLimits(HostLimits),
    Goldens,
    BuildGolden(GoldenKey),
    GoldenUsage,
    DeleteGolden(GoldenKey),
    Computers,
    Computer(ComputerId),
    Create(ComputerId, CreateComputer),
    Destroy(ComputerId),
    SetEnrollment(ComputerId, SetEnrollment),
    ClearEnrollment(ComputerId),
    Power(ComputerId, Action),
    Exec(ComputerId, ExecRequest),
}

/// What the agent answers a call its test did not script.
fn not_in_this_test() -> ErrorResponse {
    ErrorResponse {
        code: ErrorCode::Internal,
        message: "not in this test".to_owned(),
    }
}

impl Agent {
    fn answer<T: Clone>(&self, call: Call, answer: &Answer<T>) -> Result<T, ErrorResponse> {
        self.calls.lock().unwrap().push(call);
        match answer {
            Some(Ok(value)) => Ok(value.clone()),
            Some(Err(code)) => Err(ErrorResponse {
                code: *code,
                message: "fixture".to_owned(),
            }),
            None => Err(not_in_this_test()),
        }
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
}

impl HostControl for Agent {
    type Error = ErrorResponse;

    async fn host(&self) -> Result<HostInfo, ErrorResponse> {
        self.answer(Call::Host, &self.host)
    }

    async fn set_host_limits(&self, limits: HostLimits) -> Result<(), ErrorResponse> {
        self.answer(Call::SetHostLimits(limits), &self.set_host_limits)
    }

    async fn goldens(&self) -> Result<Vec<GoldenImage>, ErrorResponse> {
        self.answer(Call::Goldens, &self.goldens)
    }

    async fn build_golden(&self, key: GoldenKey) -> Result<GoldenImage, ErrorResponse> {
        self.answer(Call::BuildGolden(key), &self.build_golden)
    }

    async fn golden_usage(&self) -> Result<Vec<GoldenUsage>, ErrorResponse> {
        self.answer(Call::GoldenUsage, &self.golden_usage)
    }

    async fn delete_golden(&self, key: GoldenKey) -> Result<(), ErrorResponse> {
        self.answer(Call::DeleteGolden(key), &self.delete_golden)
    }

    async fn images(&self) -> Result<Vec<StagedImage>, ErrorResponse> {
        Err(not_in_this_test())
    }

    async fn stage_image(&self, _request: StageImage) -> Result<StagedImage, ErrorResponse> {
        Err(not_in_this_test())
    }

    async fn computers(&self) -> Result<Vec<HostComputer>, ErrorResponse> {
        self.answer(Call::Computers, &self.computers)
    }

    async fn computer(&self, computer_id: ComputerId) -> Result<HostComputer, ErrorResponse> {
        self.answer(Call::Computer(computer_id), &self.computer)
    }

    async fn create(
        &self,
        computer_id: ComputerId,
        request: CreateComputer,
    ) -> Result<HostComputer, ErrorResponse> {
        self.answer(Call::Create(computer_id, request), &self.create)
    }

    async fn destroy(&self, computer_id: ComputerId) -> Result<(), ErrorResponse> {
        self.answer(Call::Destroy(computer_id), &self.destroy)
    }

    async fn set_enrollment(
        &self,
        computer_id: ComputerId,
        request: SetEnrollment,
    ) -> Result<HostComputer, ErrorResponse> {
        self.answer(
            Call::SetEnrollment(computer_id, request),
            &self.set_enrollment,
        )
    }

    async fn clear_enrollment(&self, computer_id: ComputerId) -> Result<(), ErrorResponse> {
        self.answer(Call::ClearEnrollment(computer_id), &self.clear_enrollment)
    }

    async fn power(
        &self,
        computer_id: ComputerId,
        action: Action,
    ) -> Result<HostComputer, ErrorResponse> {
        self.answer(Call::Power(computer_id, action), &self.power)
    }

    async fn replace_system_disk(
        &self,
        _computer_id: ComputerId,
        _request: ReplaceSystemDisk,
    ) -> Result<HostComputer, ErrorResponse> {
        Err(not_in_this_test())
    }

    async fn exec(
        &self,
        computer_id: ComputerId,
        request: ExecRequest,
        mut input: ExecInputStream,
        _deadline: Option<tokio::time::Instant>,
    ) -> Result<ExecOutputStream<ErrorResponse>, ErrorResponse> {
        self.answer(Call::Exec(computer_id, request), &Some(Ok(())))?;
        let output = futures::stream::once(async move {
            let mut stdin = Vec::new();
            let frames = loop {
                match input.next().await {
                    Some(ExecInput::Stdin(bytes)) => stdin.extend(bytes),
                    Some(ExecInput::CloseStdin) => {
                        break vec![
                            ExecOutput::Stdout(stdin),
                            ExecOutput::Stderr(b"oops".to_vec()),
                            ExecOutput::Exited(3),
                        ];
                    }
                    None => {
                        break vec![ExecOutput::Failed("stdin ended without closing".to_owned())];
                    }
                }
            };
            futures::stream::iter(frames.into_iter().map(Ok))
        })
        .flatten();
        Ok(output.boxed())
    }
}

/// `agent` served over plain HTTP/2 gRPC, a fleet over it, and the agent
/// to read its calls.
async fn serve(agent: Agent) -> (FirecrackerFleet, Arc<Agent>) {
    let agent = Arc::new(agent);
    let server = firecracker_host_rpc::server::add_control(
        ServerBuilder::new(ServerSettings::default()),
        agent.clone(),
    )
    .build()
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let connections = tasks.clone();
    tasks.spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            let server = server.clone();
            let tasks = connections.clone();
            let shutdown = shutdown.clone();
            connections
                .spawn(async move { server.serve_connection(stream, tasks, shutdown).await });
        }
    });
    (FirecrackerFleet::over_plain_http(&url, config()), agent)
}

fn computer(phase: hosted_runtimes_core::lifecycle::Phase) -> Computer {
    Computer {
        id: COMPUTER_ID,
        team_id: Uuid::nil(),
        name: hosted_runtimes_core::models::ComputerName::try_new("Fixture computer").unwrap(),
        resources: ComputerResources {
            vcpus: hosted_runtimes_core::spec::Vcpus::new(4),
            memory_gib: hosted_runtimes_core::spec::MemoryGib::new(8),
            disk_gib: hosted_runtimes_core::spec::DiskGib::new(100),
        },
        catalog_entry: hosted_runtimes_core::spec::CatalogEntryId::try_new(
            "standard@2026-10".to_owned(),
        )
        .unwrap(),
        host: hosted_runtimes_core::ids::HostId::new(Uuid::nil()),
        state: hosted_runtimes_core::fakes::state(phase),
        harness_id: None,
        created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
        created_at: "2026-11-05T10:00:00Z".parse().unwrap(),
        enrolled_at: None,
        hibernated_at: None,
        setup_completed_at: None,
        default_agent_id: None,
        image: None,
        enrollment_generation: Default::default(),
    }
}

fn provisioning() -> Computer {
    computer(hosted_runtimes_core::lifecycle::Phase::Provisioning { start: true })
}

/// The agent's answer for the fixture computer.
fn host_computer(control_plane_id: &str, generation: u32, state: PowerState) -> HostComputer {
    HostComputer {
        computer_id: COMPUTER_ID,
        control_plane_id: ControlPlaneId::try_new(control_plane_id).unwrap(),
        generation: EnrollmentGeneration::new(generation),
        pairing_id: Some(PairingId::new_from_uuid(Uuid::from_u128(1))),
        image: GuestImage::try_new("macro-box/2026-11-17").unwrap(),
        previous_image: None,
        role: ComputerRole::Person,
        resources: HostResources {
            vcpus: 4,
            memory_mib: 8192,
            root_disk_gib: 32,
            home_disk_gib: 68,
        },
        state,
        enrollment_present: true,
        created_at: "2026-11-17T12:00:00Z".parse().unwrap(),
        usage: None,
        restore_pending: false,
        last_launch: None,
    }
}

/// Records what creation asked of the enrollment.
#[derive(Default)]
struct FixtureEnrollment {
    claimed: bool,
    /// Issue an agent teammate's enrollment.
    agent: bool,
    checked: std::sync::Mutex<Vec<Option<PairingId>>>,
    issued: std::sync::atomic::AtomicUsize,
}

impl FleetEnrollment for FixtureEnrollment {
    async fn claimed(&self, pairing: Option<PairingId>) -> Result<bool, EnrollmentIssueError> {
        self.checked.lock().unwrap().push(pairing);
        Ok(self.claimed)
    }

    async fn issue(
        &self,
    ) -> Result<hosted_runtimes_core::enrollment::Enrollment, EnrollmentIssueError> {
        self.issued
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(hosted_runtimes_core::fakes::enrollment(
            COMPUTER_ID,
            self.agent,
        ))
    }
}

#[tokio::test]
async fn a_new_computer_is_restored_with_its_shape_and_enrollment() {
    let (fleet, agent) = serve(Agent {
        computer: Some(Err(ErrorCode::NotFound)),
        create: Some(Ok(host_computer("test-a", 1, PowerState::Running))),
        ..Default::default()
    })
    .await;
    let enrollment = FixtureEnrollment::default();

    let image = fleet
        .create(
            &provisioning(),
            EnrollmentGeneration::new(1),
            &enrollment,
            &GuestImage::try_new("macro-box/2026-11-17").unwrap(),
            true,
        )
        .await
        .unwrap();

    assert_eq!(image, GuestImage::try_new("macro-box/2026-11-17").unwrap());
    assert_eq!(
        enrollment.issued.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    let calls = agent.calls();
    let [
        Call::Computer(COMPUTER_ID),
        Call::Create(COMPUTER_ID, request),
    ] = calls.as_slice()
    else {
        panic!("one lookup, then one create: {calls:?}");
    };
    assert_eq!(
        request.control_plane_id,
        ControlPlaneId::try_new("test-a").unwrap()
    );
    assert_eq!(request.generation, EnrollmentGeneration::new(1));
    assert_eq!(
        request.pairing_id,
        Some(PairingId::new_from_uuid(Uuid::from_u128(1)))
    );
    assert_eq!(
        request.image,
        GuestImage::try_new("macro-box/2026-11-17").unwrap()
    );
    assert_eq!(request.role, ComputerRole::Person);
    assert_eq!(
        request.resources,
        HostResources {
            vcpus: 4,
            memory_mib: 8192,
            root_disk_gib: 32,
            home_disk_gib: 68,
        }
    );
    assert!(request.start);
    assert!(!request.return_when_resumed);
    assert_eq!(
        request.enrollment.0["computer_id"],
        serde_json::json!(COMPUTER_ID.to_string())
    );
    assert_eq!(request.enrollment.0["generation"], serde_json::json!(1));
}

#[tokio::test]
async fn an_agent_teammates_computer_is_restored_as_an_agent_from_the_agent_image() {
    let mut answer = host_computer("test-a", 1, PowerState::Running);
    answer.image = GuestImage::try_new("macro-box-agent/2026-11-17").unwrap();
    answer.role = ComputerRole::Agent;
    let (fleet, agent) = serve(Agent {
        computer: Some(Err(ErrorCode::NotFound)),
        create: Some(Ok(answer)),
        ..Default::default()
    })
    .await;

    let image = fleet
        .create(
            &provisioning(),
            EnrollmentGeneration::new(1),
            &FixtureEnrollment {
                agent: true,
                ..Default::default()
            },
            &GuestImage::try_new("macro-box-agent/2026-11-17").unwrap(),
            true,
        )
        .await
        .unwrap();

    assert_eq!(
        image,
        GuestImage::try_new("macro-box-agent/2026-11-17").unwrap()
    );
    let calls = agent.calls();
    let [Call::Computer(_), Call::Create(_, request)] = calls.as_slice() else {
        panic!("one lookup, then one create: {calls:?}");
    };
    assert_eq!(
        request.image,
        GuestImage::try_new("macro-box-agent/2026-11-17").unwrap()
    );
    assert_eq!(request.role, ComputerRole::Agent);
    // Its guest daemon claims with the guest secret: no harness pairing.
    assert_eq!(request.pairing_id, None);
    assert_eq!(request.enrollment.0["role"], "agent");
    assert!(request.enrollment.0.get("guest_secret").is_some());
}

#[tokio::test]
async fn a_claimed_guest_completes_creation_without_a_new_enrollment() {
    let (fleet, agent) = serve(Agent {
        computer: Some(Ok(host_computer("test-a", 1, PowerState::Running))),
        ..Default::default()
    })
    .await;
    let enrollment = FixtureEnrollment {
        claimed: true,
        ..Default::default()
    };

    let image = fleet
        .create(
            &provisioning(),
            EnrollmentGeneration::new(1),
            &enrollment,
            &GuestImage::try_new("macro-box/2026-11-17").unwrap(),
            true,
        )
        .await
        .unwrap();

    assert_eq!(image, GuestImage::try_new("macro-box/2026-11-17").unwrap());
    assert_eq!(
        *enrollment.checked.lock().unwrap(),
        vec![Some(PairingId::new_from_uuid(Uuid::from_u128(1)))]
    );
    assert_eq!(
        enrollment.issued.load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    assert_eq!(agent.calls(), vec![Call::Computer(COMPUTER_ID)]);
}

#[tokio::test]
async fn an_unclaimed_guest_gets_a_fresh_enrollment_and_is_started() {
    let (fleet, agent) = serve(Agent {
        computer: Some(Ok(host_computer("test-a", 1, PowerState::Hibernated))),
        set_enrollment: Some(Ok(host_computer("test-a", 1, PowerState::Hibernated))),
        power: Some(Ok(host_computer("test-a", 1, PowerState::Running))),
        ..Default::default()
    })
    .await;

    fleet
        .create(
            &provisioning(),
            EnrollmentGeneration::new(1),
            &FixtureEnrollment::default(),
            &GuestImage::try_new("macro-box/2026-11-17").unwrap(),
            true,
        )
        .await
        .unwrap();

    let calls = agent.calls();
    let [
        Call::Computer(COMPUTER_ID),
        Call::SetEnrollment(COMPUTER_ID, request),
        Call::Power(COMPUTER_ID, Action::Start),
    ] = calls.as_slice()
    else {
        panic!("a lookup, a new enrollment, then a start: {calls:?}");
    };
    assert_eq!(request.generation, EnrollmentGeneration::new(1));
    assert_eq!(
        request.pairing_id,
        Some(PairingId::new_from_uuid(Uuid::from_u128(1)))
    );
    assert_eq!(
        request.enrollment.0["computer_id"],
        serde_json::json!(COMPUTER_ID.to_string())
    );
}

#[tokio::test]
async fn a_guest_of_another_generation_or_control_plane_is_never_reused() {
    for (control_plane_id, generation) in [("test-a", 2), ("test-b", 1)] {
        let (fleet, _agent) = serve(Agent {
            computer: Some(Ok(host_computer(
                control_plane_id,
                generation,
                PowerState::Running,
            ))),
            ..Default::default()
        })
        .await;

        let error = fleet
            .create(
                &provisioning(),
                EnrollmentGeneration::new(1),
                &FixtureEnrollment::default(),
                &GuestImage::try_new("macro-box/2026-11-17").unwrap(),
                true,
            )
            .await
            .unwrap_err();

        assert!(
            matches!(error, FirecrackerFleetError::EnrollmentMismatch { .. }),
            "{error:?}"
        );
    }
}

#[tokio::test]
async fn a_missing_guest_of_a_running_computer_is_lost_not_recreated() {
    let (fleet, agent) = serve(Agent {
        computer: Some(Err(ErrorCode::NotFound)),
        ..Default::default()
    })
    .await;

    let error = fleet
        .create(
            &computer(hosted_runtimes_core::lifecycle::Phase::Running),
            EnrollmentGeneration::new(1),
            &FixtureEnrollment::default(),
            &GuestImage::try_new("macro-box/2026-11-17").unwrap(),
            true,
        )
        .await
        .unwrap_err();

    assert!(error.is_missing());
    assert_eq!(agent.calls(), vec![Call::Computer(COMPUTER_ID)]);
}

#[tokio::test]
async fn stopping_destroying_and_clearing_a_missing_guest_succeed() {
    let (fleet, agent) = serve(Agent {
        power: Some(Err(ErrorCode::NotFound)),
        destroy: Some(Err(ErrorCode::NotFound)),
        clear_enrollment: Some(Err(ErrorCode::NotFound)),
        ..Default::default()
    })
    .await;

    fleet.stop(COMPUTER_ID).await.unwrap();
    fleet.destroy(COMPUTER_ID).await.unwrap();
    fleet.clear_enrollment(COMPUTER_ID).await.unwrap();

    assert_eq!(
        agent.calls(),
        vec![
            Call::Power(COMPUTER_ID, Action::Stop),
            Call::Destroy(COMPUTER_ID),
            Call::ClearEnrollment(COMPUTER_ID),
        ]
    );
}

#[tokio::test]
async fn error_codes_decide_lost_permanent_not_running_and_retried() {
    for (code, missing, permanent, not_running) in [
        (ErrorCode::NotFound, true, false, false),
        (ErrorCode::GenerationMismatch, false, true, false),
        (ErrorCode::InvalidState, false, false, true),
        (ErrorCode::ImageMissing, false, true, false),
        (ErrorCode::GoldenNotReady, false, false, false),
        (ErrorCode::NoNetworkSlot, false, false, false),
        (ErrorCode::GuestUnreachable, false, false, false),
    ] {
        let (fleet, _agent) = serve(Agent {
            power: Some(Err(code)),
            ..Default::default()
        })
        .await;

        let error = fleet.start(COMPUTER_ID).await.unwrap_err();

        assert_eq!(
            (
                error.is_missing(),
                error.is_permanent(),
                error.is_not_running()
            ),
            (missing, permanent, not_running),
            "{code:?}"
        );
    }
}

#[tokio::test]
async fn listing_keeps_this_control_planes_guests_and_counts_sleeping_ones_as_on() {
    let mut foreign = host_computer("test-b", 1, PowerState::Running);
    foreign.computer_id =
        ComputerId::new_from_uuid(Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0002));
    let (fleet, _agent) = serve(Agent {
        computers: Some(Ok(vec![
            host_computer("test-a", 1, PowerState::Paused),
            foreign,
        ])),
        ..Default::default()
    })
    .await;

    let instances = fleet.instances().await.unwrap();

    assert_eq!(
        instances,
        vec![FleetInstance {
            computer_id: COMPUTER_ID,
            status: InstanceStatus::Running,
            control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
            created_at: Some("2026-11-17T12:00:00Z".parse().unwrap()),
        }]
    );
}

#[tokio::test]
async fn the_host_registers_under_its_row_name_with_the_rows_policy() {
    let (fleet, _agent) = serve(Agent {
        host: Some(Ok(HostInfo {
            name: "microvm-profile-1".to_owned(),
            firecracker_version: "v1.18.0".to_owned(),
            agent_version: None,
            limits: None,
            cpus: 32,
            memory_total_bytes: 128 * BYTES_PER_GIB,
            memory_available_bytes: 100 * BYTES_PER_GIB,
            guest_resident_memory_bytes: 4 * BYTES_PER_GIB,
            ksm_shared_bytes: 0,
            network_slots: NetworkSlots {
                total: 128,
                free: 120,
            },
            images: vec![GuestImage::try_new("macro-box/2026-11-17").unwrap()],
            goldens: vec![],
            move_address: None,
        })),
        ..Default::default()
    })
    .await;

    assert_eq!(
        fleet.host().await.unwrap(),
        HostRegistration {
            name: hosted_runtimes_core::models::HostName::try_new("microvm-1").unwrap(),
            vcpus: 32,
            memory_gb: 128,
        }
    );
}

#[tokio::test]
async fn resources_match_compares_the_sold_shape() {
    let (fleet, _agent) = serve(Agent {
        computer: Some(Ok(host_computer("test-a", 1, PowerState::Running))),
        ..Default::default()
    })
    .await;
    let mut bigger = provisioning();
    bigger.resources.memory_gib = hosted_runtimes_core::spec::MemoryGib::new(16);

    assert!(fleet.resources_match(&provisioning()).await.unwrap());
    assert!(!fleet.resources_match(&bigger).await.unwrap());
}

#[tokio::test]
async fn goldens_are_asked_for_in_the_shape_new_computers_are_restored_in() {
    use hosted_runtimes_core::image_upgrade::{GoldenState, HostImages, new_computer_shapes};

    let key = GoldenKey {
        image: GuestImage::try_new("macro-box/2026-11-17").unwrap(),
        vcpus: 4,
        memory_mib: 8192,
    };
    let (fleet, agent) = serve(Agent {
        build_golden: Some(Ok(GoldenImage {
            key: key.clone(),
            state: HostGoldenState::Building,
        })),
        goldens: Some(Ok(vec![
            GoldenImage {
                key: GoldenKey {
                    image: GuestImage::try_new("macro-box/2026-11-17").unwrap(),
                    vcpus: 8,
                    memory_mib: 16384,
                },
                state: HostGoldenState::Building,
            },
            GoldenImage {
                key: key.clone(),
                state: HostGoldenState::Failed {
                    message: "the guest never settled".to_owned(),
                },
            },
        ])),
        ..Default::default()
    })
    .await;
    let image = GuestImage::try_new("macro-box/2026-11-17").unwrap();
    let [shape] = new_computer_shapes();

    assert_eq!(
        fleet.build_golden(&image, shape).await.unwrap(),
        GoldenState::Building
    );
    assert_eq!(
        fleet.golden(&image, shape).await.unwrap(),
        GoldenState::Failed("the guest never settled".to_owned())
    );
    assert_eq!(
        fleet
            .golden(
                &GuestImage::try_new("macro-box-agent/2026-11-17").unwrap(),
                shape
            )
            .await
            .unwrap(),
        GoldenState::Absent
    );
    let builds: Vec<Call> = agent
        .calls()
        .into_iter()
        .filter(|call| matches!(call, Call::BuildGolden(_)))
        .collect();
    assert_eq!(builds, vec![Call::BuildGolden(key)]);
}

#[tokio::test]
async fn goldens_report_their_dependents_and_a_golden_in_use_is_kept_not_failed() {
    use hosted_runtimes_core::image_upgrade::{
        GoldenDeletion, GoldenState, HostGolden, HostImages,
    };

    let key = GoldenKey {
        image: GuestImage::try_new("macro-box/2026-11-17").unwrap(),
        vcpus: 4,
        memory_mib: 8192,
    };
    let golden = HostGolden {
        image: key.image.clone(),
        vcpus: key.vcpus,
        memory_mib: key.memory_mib,
        state: GoldenState::Building,
        clones: 2,
        computers: 1,
    };
    let (listing, _) = serve(Agent {
        golden_usage: Some(Ok(vec![GoldenUsage {
            key: key.clone(),
            state: HostGoldenState::Building,
            clones: 2,
            computers: 1,
        }])),
        delete_golden: Some(Ok(())),
        ..Default::default()
    })
    .await;
    let (in_use, in_use_agent) = serve(Agent {
        delete_golden: Some(Err(ErrorCode::GoldenInUse)),
        ..Default::default()
    })
    .await;
    let (failing, _) = serve(Agent {
        delete_golden: Some(Err(ErrorCode::Internal)),
        ..Default::default()
    })
    .await;

    assert_eq!(listing.goldens().await.unwrap(), vec![golden.clone()]);
    assert_eq!(
        listing.delete_golden(&golden).await.unwrap(),
        GoldenDeletion::Deleted
    );
    assert_eq!(
        in_use.delete_golden(&golden).await.unwrap(),
        GoldenDeletion::InUse
    );
    assert_eq!(in_use_agent.calls(), vec![Call::DeleteGolden(key)]);
    assert!(failing.delete_golden(&golden).await.is_err());
}

/// The one program the agent ran.
fn executed(agent: &Agent) -> ExecRequest {
    let calls = agent.calls();
    let [Call::Exec(COMPUTER_ID, request)] = calls.as_slice() else {
        panic!("one exec in the fixture computer: {calls:?}");
    };
    request.clone()
}

#[tokio::test]
async fn exec_streams_stdin_to_stdout_as_the_macro_user_and_reports_the_exit_code() {
    let (fleet, agent) = serve(Agent::default()).await;

    let mut process = fleet.exec(COMPUTER_ID, &["cat"]).await.unwrap();
    process.stdin.write_all(b"hello").await.unwrap();
    drop(process.stdin);
    let mut stdout = String::new();
    let (read, exit) = tokio::join!(process.stdout.read_to_string(&mut stdout), process.exit);
    read.unwrap();

    assert_eq!(exit.unwrap(), 3);
    assert_eq!(stdout, "hello");
    let request = executed(&agent);
    assert_eq!(request.argv, vec!["cat"]);
    assert_eq!(request.uid, GUEST_USER.uid);
    assert_eq!(request.cwd, GUEST_USER.home);
    assert_eq!(request.gid, GUEST_USER.gid);
}

#[tokio::test]
async fn exec_output_reaches_a_caller_that_reads_it_before_waiting_for_the_exit() {
    let (fleet, agent) = serve(Agent::default()).await;

    let mut process = fleet.exec(COMPUTER_ID, &["cat"]).await.unwrap();
    process.stdin.write_all(b"hello\n").await.unwrap();
    drop(process.stdin);
    // harnessd's exchange reads its one answer line, then waits for the exit.
    let mut line = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio::io::AsyncBufReadExt::read_line(
            &mut tokio::io::BufReader::new(process.stdout),
            &mut line,
        ),
    )
    .await
    .expect("stdout flows before the exit is awaited")
    .unwrap();

    assert_eq!(line, "hello\n");
    assert_eq!(process.exit.await.unwrap(), 3);
    assert_eq!(executed(&agent).uid, GUEST_USER.uid);
}

#[tokio::test]
async fn restarting_an_agents_daemon_runs_systemctl_as_root_and_fails_on_a_nonzero_exit() {
    let (fleet, agent) = serve(Agent::default()).await;

    let error = fleet
        .restart_daemon(
            COMPUTER_ID,
            hosted_runtimes_core::enrollment::ComputerRole::Agent,
        )
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            FirecrackerFleetError::Exec(ExecFailure::ExitCode { code: 3 })
        ),
        "{error:?}"
    );
    let request = executed(&agent);
    assert_eq!(
        request.argv,
        vec!["systemctl", "restart", "teammate-guest.service"]
    );
    assert_eq!(request.uid, ROOT);
}
