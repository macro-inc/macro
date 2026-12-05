mod agent;
mod data_disk;
mod effect_concurrency;
mod host_scope;
mod image_upgrade;
mod moves;
mod redeploy;
mod runtime_update;
mod setup_notice;

use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::domain::enrollment::DeviceSecret;
use crate::domain::ids::PairingId;
use crate::domain::image::GuestImage;
use crate::domain::models::ComputerName;
use uuid::Uuid;

use super::*;
use crate::domain::fakes::{FakeError, FakeRepo, FakeSetupNotices, FixedClock, HOST, TEAM, now};
use crate::domain::lifecycle::ComputerState;
use crate::domain::models::{ControlPlaneId, HostRegistration, NewReservation};
use crate::domain::ports::{DefaultAgent, GuestProcess, HostedPairing};

const HARNESS: HarnessId =
    HarnessId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0c0c));
const DEFAULT_AGENT: bot_id::BotId =
    bot_id::BotId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0a0a));

#[derive(Debug, thiserror::Error)]
enum FakeFleetError {
    #[error("fleet unavailable")]
    Unavailable,
    #[error(transparent)]
    Enrollment(#[from] EnrollmentIssueError),
    #[error("instance missing")]
    Missing,
    #[error("request rejected")]
    Rejected,
    #[error("golden not ready")]
    GoldenNotReady,
}

impl FleetError for FakeFleetError {
    fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    fn is_permanent(&self) -> bool {
        matches!(self, Self::Rejected)
    }
}

/// Records fleet calls; `create` fails `failures` times first.
#[derive(Default)]
struct FakeFleet {
    start_gate: Option<std::sync::Arc<redeploy::FleetGate>>,
    host_failures: Mutex<u32>,
    host_attempts: AtomicU32,
    failures: Mutex<u32>,
    /// `create` is refused as invalid.
    rejects: bool,
    missing: bool,
    lose_during_create: std::sync::atomic::AtomicBool,
    calls: Mutex<Vec<String>>,
    enrollments: Mutex<Vec<(Enrollment, bool)>>,
    created: Mutex<HashMap<ComputerId, (EnrollmentGeneration, PairingId)>>,
    /// Each guest's data disk, named by the generation that created it.
    volumes: Mutex<HashMap<ComputerId, String>>,
    instances: Mutex<Vec<FleetInstance>>,
    /// The host name it registers; `runtime-dev-1` when unset.
    host_name: Option<&'static str>,
    /// `stage_image` requests that fail before reaching the host.
    stage_failures: Mutex<u32>,
    /// What `staged_image` answers, first to last; the last one repeats.
    staged: Mutex<Vec<crate::domain::image_upgrade::StagedImage>>,
    /// What `golden` and `build_golden` answer, first to last; the last
    /// repeats, and every golden is ready when it is empty.
    goldens: Mutex<Vec<crate::domain::image_upgrade::GoldenState>>,
    /// Images `build_golden` refuses: the host lacks their files.
    missing_images: Mutex<Vec<String>>,
    /// Images whose system disk does not boot.
    broken_images: Mutex<Vec<String>>,
    /// Images whose golden is still being built.
    building_images: Mutex<Vec<String>>,
    /// Images the host refuses before touching the computer.
    refused_images: Mutex<Vec<String>>,
    /// Images whose replacement fails after the host stopped the computer,
    /// leaving it stopped on its old disk.
    put_back_images: Mutex<Vec<String>>,
    /// Each computer's system disk: image, previous image, running.
    system_disks: Mutex<HashMap<ComputerId, (String, Option<String>, bool)>>,
    /// What a runtime update reports as it runs, first to last.
    runtime_progress: Vec<crate::domain::runtime_update::RuntimeUpdateProgress>,
    /// When set, a runtime update waits for it after its progress.
    runtime_release: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    /// How guest runtime updates end; applied when unset.
    runtime_outcome: Option<crate::domain::runtime_update::RuntimeUpdateOutcome>,
}

impl crate::domain::runtime_update::GuestRuntimeUpdate for FakeFleet {
    type Err = FakeFleetError;

    /// Reports `runtime_progress`, waits for `runtime_release` and applies.
    async fn update_guest_runtime(
        &self,
        computer: ComputerId,
        update: Uuid,
        bundle: &crate::domain::runtime_update::RuntimeBundle,
        progress: tokio::sync::mpsc::UnboundedSender<
            crate::domain::runtime_update::RuntimeUpdateProgress,
        >,
    ) -> Result<crate::domain::runtime_update::GuestRuntimeUpdateReport, FakeFleetError> {
        self.calls.lock().unwrap().push(format!(
            "update runtime {computer} {update} {}",
            bundle.version
        ));
        let mut from_version = None;
        for step in &self.runtime_progress {
            if let crate::domain::runtime_update::RuntimeUpdateProgress::Replacing {
                from: version,
            } = step
            {
                from_version = Some(version.clone());
            }
            progress.send(step.clone()).unwrap();
        }
        let release = self.runtime_release.lock().unwrap().take();
        if let Some(release) = release {
            release.await.unwrap();
        }
        Ok(crate::domain::runtime_update::GuestRuntimeUpdateReport {
            outcome: self
                .runtime_outcome
                .unwrap_or(crate::domain::runtime_update::RuntimeUpdateOutcome::Applied),
            from_version,
        })
    }

    async fn runtime_update_settled(&self, _computer: ComputerId) -> Result<(), FakeFleetError> {
        Ok(())
    }
}

const BASE_IMAGE: &str = "macro-box/2026-11-01";

impl Fleet for FakeFleet {
    type Err = FakeFleetError;

    fn control_plane_id(&self) -> &ControlPlaneId {
        static ID: std::sync::LazyLock<ControlPlaneId> =
            std::sync::LazyLock::new(|| ControlPlaneId::try_new("test-a").unwrap());
        &ID
    }

    async fn create(
        &self,
        computer: &Computer,
        generation: EnrollmentGeneration,
        enrollment: &impl FleetEnrollment,
        start: bool,
    ) -> Result<GuestImage, FakeFleetError> {
        let image = GuestImage::try_new(BASE_IMAGE).unwrap();
        if self.rejects {
            return Err(FakeFleetError::Rejected);
        }
        {
            let mut failures = self.failures.lock().unwrap();
            if *failures > 0 {
                *failures -= 1;
                return Err(FakeFleetError::Unavailable);
            }
        }
        let existing = if self.missing {
            None
        } else {
            self.created.lock().unwrap().get(&computer.id).copied()
        };
        if let Some((stored, pairing)) = existing {
            assert_eq!(stored, generation);
            if enrollment.claimed(pairing).await? {
                return Ok(image);
            }
        }
        let enrollment = enrollment.issue().await?;
        if self.lose_during_create.swap(false, Ordering::SeqCst) {
            return Err(FakeFleetError::Missing);
        }
        self.created
            .lock()
            .unwrap()
            .insert(computer.id, (generation, enrollment.pairing_id));
        self.enrollments.lock().unwrap().push((enrollment, start));
        if existing.is_some() {
            self.restart(computer.id).await?;
        } else {
            // A recreated guest reuses a volume its lost predecessor left.
            self.volumes
                .lock()
                .unwrap()
                .entry(computer.id)
                .or_insert_with(|| format!("data-{}", generation.get()));
        }
        Ok(image)
    }

    async fn start(&self, id: ComputerId) -> Result<(), FakeFleetError> {
        self.calls.lock().unwrap().push(format!("start {id}"));
        if let Some(disk) = self.system_disks.lock().unwrap().get_mut(&id) {
            disk.2 = true;
        }
        if let Some(gate) = &self.start_gate {
            gate.wait().await;
        }
        if self.missing {
            return Err(FakeFleetError::Missing);
        }
        Ok(())
    }

    async fn stop(&self, id: ComputerId) -> Result<(), FakeFleetError> {
        self.calls.lock().unwrap().push(format!("stop {id}"));
        Ok(())
    }

    async fn restart(&self, id: ComputerId) -> Result<(), FakeFleetError> {
        self.calls.lock().unwrap().push(format!("restart {id}"));
        if self.missing {
            return Err(FakeFleetError::Missing);
        }
        Ok(())
    }

    async fn restart_macrod(&self, id: ComputerId) -> Result<(), FakeFleetError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("restart_macrod {id}"));
        Ok(())
    }

    async fn destroy(&self, id: ComputerId) -> Result<(), FakeFleetError> {
        self.calls.lock().unwrap().push(format!("destroy {id}"));
        self.volumes.lock().unwrap().remove(&id);
        Ok(())
    }

    async fn clear_enrollment(&self, id: ComputerId) -> Result<(), FakeFleetError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("clear_enrollment {id}"));
        Ok(())
    }

    async fn resources_match(&self, _computer: &Computer) -> Result<bool, Self::Err> {
        Ok(true)
    }

    async fn instances(&self) -> Result<Vec<FleetInstance>, FakeFleetError> {
        Ok(self.instances.lock().unwrap().clone())
    }

    async fn host(&self) -> Result<HostRegistration, FakeFleetError> {
        self.host_attempts.fetch_add(1, Ordering::SeqCst);
        let mut failures = self.host_failures.lock().unwrap();
        if *failures > 0 {
            *failures -= 1;
            return Err(FakeFleetError::Unavailable);
        }
        Ok(HostRegistration {
            name: crate::domain::models::HostName::try_new(
                self.host_name.unwrap_or("runtime-dev-1"),
            )
            .unwrap(),
            vcpus: 16,
            memory_gb: 31,
        })
    }

    async fn memory(&self) -> Result<crate::domain::ports::HostMemory, FakeFleetError> {
        Ok(crate::domain::ports::HostMemory {
            report: crate::domain::overcommit::MemoryReport {
                resident_memory_mib: 0,
                reported_at: now(),
            },
            limits: crate::domain::ports::HostLimitsState::Unsupported,
            guests: Vec::new(),
        })
    }

    async fn set_host_limits(
        &self,
        limits: crate::domain::overcommit::HostAgentLimits,
    ) -> Result<(), FakeFleetError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("set_host_limits {limits:?}"));
        Ok(())
    }

    async fn hibernate(&self, id: ComputerId) -> Result<(), FakeFleetError> {
        self.calls.lock().unwrap().push(format!("hibernate {id}"));
        Ok(())
    }

    async fn exec(
        &self,
        id: ComputerId,
        argv: &[&str],
    ) -> Result<GuestProcess<FakeFleetError>, FakeFleetError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("exec {id} {}", argv.join(" ")));
        Ok(crate::domain::fakes::scripted_process(|_| (Vec::new(), 0)))
    }

    async fn install_first_runtime(
        &self,
        id: ComputerId,
        bundle: &crate::domain::runtime_update::RuntimeBundle,
    ) -> Result<Option<crate::domain::runtime_update::FirstInstall>, rootcause::Report> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("install first runtime {id} {}", bundle.version));
        Ok(Some(crate::domain::runtime_update::FirstInstall {
            outcome: crate::domain::runtime_update::RuntimeUpdateOutcome::Applied,
            reason: None,
        }))
    }
}

#[tokio::test]
async fn unavailable_host_does_not_abort_startup_and_registration_retries_with_backoff() {
    struct TestClock(Mutex<DateTime<Utc>>);
    impl Clock for TestClock {
        fn now(&self) -> DateTime<Utc> {
            *self.0.lock().unwrap()
        }
    }
    let operator = ComputerOperator::start(
        FakeRepo::default(),
        FakeFleet {
            host_failures: Mutex::new(4),
            ..Default::default()
        },
        FakeHarnesses::default(),
        FakeSetupNotices::default(),
        TestClock(Mutex::new(now())),
        std::sync::Arc::new(crate::domain::fakes::FixedDeployment),
    )
    .await
    .unwrap();
    assert!(operator.run_fleet_effects().await.is_err());
    assert!(operator.fire_timers().await.is_err());
    assert!(operator.reconcile().await.is_err());
    assert_eq!(operator.fleet.host_attempts.load(Ordering::SeqCst), 1);

    *operator.clock.0.lock().unwrap() += Duration::seconds(10);
    assert!(operator.run_fleet_effects().await.is_err());
    assert_eq!(operator.fleet.host_attempts.load(Ordering::SeqCst), 2);
    *operator.clock.0.lock().unwrap() += Duration::seconds(19);
    assert!(operator.run_fleet_effects().await.is_err());
    assert_eq!(operator.fleet.host_attempts.load(Ordering::SeqCst), 2);

    *operator.clock.0.lock().unwrap() += Duration::seconds(1);
    assert!(operator.run_fleet_effects().await.is_err());
    assert_eq!(operator.fleet.host_attempts.load(Ordering::SeqCst), 3);
    *operator.clock.0.lock().unwrap() += Duration::seconds(40);
    assert!(operator.run_fleet_effects().await.is_err());
    assert_eq!(operator.fleet.host_attempts.load(Ordering::SeqCst), 4);
    *operator.clock.0.lock().unwrap() += Duration::seconds(59);
    assert!(operator.run_fleet_effects().await.is_err());
    assert_eq!(operator.fleet.host_attempts.load(Ordering::SeqCst), 4);
    *operator.clock.0.lock().unwrap() += Duration::seconds(1);
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 0);
    operator.reconcile().await.unwrap();
    assert_eq!(operator.fire_timers().await.unwrap(), 0);
    assert_eq!(operator.fleet.host_attempts.load(Ordering::SeqCst), 5);
}

/// Records each hosted pairing created; `lose_response` drops the next
/// response after the pairing exists. `fail_default_agent` fails every
/// default agent request after recording it.
#[derive(Default)]
struct FakeHarnesses {
    claimed: std::sync::atomic::AtomicBool,
    lose_response: std::sync::atomic::AtomicBool,
    enrollments: Mutex<Vec<Option<HarnessId>>>,
    fail_default_agent: std::sync::atomic::AtomicBool,
    default_agents: Mutex<Vec<(ComputerId, HarnessId)>>,
    delivered_agents: Mutex<Vec<(HarnessId, ComputerId, EnrollmentGeneration)>>,
    redelivered_agents: Mutex<Vec<(HarnessId, ComputerId, EnrollmentGeneration)>>,
    /// What the next redeliveries come to; sent when unset.
    redelivery_hand_off: Mutex<Option<crate::domain::agent_redelivery::RedeliveryHandOff>>,
}

impl Harnesses for FakeHarnesses {
    type Err = FakeError;

    async fn create_hosted_pairing(&self, computer: &Computer) -> Result<HostedPairing, FakeError> {
        if let Some(harness_id) = computer.harness_id {
            assert_eq!(harness_id, HARNESS);
        }
        let mut enrollments = self.enrollments.lock().unwrap();
        let generation = enrollments.len() as u128;
        enrollments.push(computer.harness_id);
        if self.lose_response.swap(false, Ordering::SeqCst) {
            return Err(FakeError::Storage);
        }
        Ok(HostedPairing {
            pairing_id: PairingId::new_from_uuid(Uuid::from_u128(
                0x0000_0000_0000_7000_8000_0000_0000_0909 + generation,
            )),
            device_secret: DeviceSecret::new(if generation == 0 {
                "secret".to_owned()
            } else {
                format!("secret-{generation}")
            }),
        })
    }

    async fn pairing_claimed(&self, _pairing_id: PairingId) -> Result<bool, FakeError> {
        Ok(self.claimed.load(Ordering::SeqCst))
    }

    async fn computer_for(&self, harness_id: HarnessId) -> Result<Option<ComputerId>, FakeError> {
        Ok((harness_id == HARNESS).then_some(ComputerId::new_from_uuid(Uuid::from_u128(1))))
    }

    async fn revoke(&self, _computer: &Computer) -> Result<(), FakeError> {
        Ok(())
    }

    async fn deliver_agent(
        &self,
        harness_id: HarnessId,
        computer_id: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<(), FakeError> {
        self.delivered_agents
            .lock()
            .unwrap()
            .push((harness_id, computer_id, generation));
        Ok(())
    }

    async fn redeliver_agent(
        &self,
        harness_id: HarnessId,
        computer_id: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<crate::domain::agent_redelivery::RedeliveryHandOff, FakeError> {
        self.redelivered_agents
            .lock()
            .unwrap()
            .push((harness_id, computer_id, generation));
        Ok(self
            .redelivery_hand_off
            .lock()
            .unwrap()
            .unwrap_or(crate::domain::agent_redelivery::RedeliveryHandOff::Sent))
    }

    async fn create_default_agent(
        &self,
        computer: &Computer,
        harness_id: HarnessId,
    ) -> Result<DefaultAgent, FakeError> {
        self.default_agents
            .lock()
            .unwrap()
            .push((computer.id, harness_id));
        if self.fail_default_agent.load(Ordering::SeqCst) {
            return Err(FakeError::Storage);
        }
        Ok(DefaultAgent::Created {
            agent_id: DEFAULT_AGENT,
        })
    }
}

async fn operator(
    fleet: FakeFleet,
) -> ComputerOperator<FakeRepo, FakeFleet, FakeHarnesses, FixedClock, FakeSetupNotices> {
    ComputerOperator::start(
        FakeRepo {
            sold_units: 9,
            ..FakeRepo::default()
        },
        fleet,
        FakeHarnesses::default(),
        FakeSetupNotices::default(),
        FixedClock,
        std::sync::Arc::new(crate::domain::fakes::FixedDeployment),
    )
    .await
    .unwrap()
}

async fn paid_computer<Machines: crate::domain::ports::Fleets>(
    operator: &ComputerOperator<FakeRepo, Machines, FakeHarnesses, FixedClock, FakeSetupNotices>,
) -> ComputerId {
    let id = ComputerId::new_from_uuid(Uuid::from_u128(1));
    operator
        .repo
        .reserve(
            NewReservation {
                id,
                team_id: TEAM,
                purchase_key: crate::domain::models::PurchaseKey::try_new(
                    "buy-dialog-1".to_owned(),
                )
                .unwrap(),
                name: ComputerName::try_new("Ada").unwrap(),
                resources: crate::domain::spec::ComputerResources {
                    vcpus: crate::domain::spec::Vcpus::new(4),
                    memory_gib: crate::domain::spec::MemoryGib::new(8),
                    disk_gib: crate::domain::spec::DiskGib::new(100),
                },
                catalog_entry: crate::domain::spec::CatalogEntryId::try_new(
                    "standard@2026-11".to_owned(),
                )
                .unwrap(),
                created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
                provision_traceparent: None,
                agent: None,
            },
            now(),
            now() + Duration::minutes(15),
        )
        .await
        .unwrap();
    operator
        .repo
        .convert_reservation(id, now())
        .await
        .unwrap()
        .unwrap();
    id
}

#[tokio::test]
async fn create_enrolls_the_computer_and_connection_makes_it_ready() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;

    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);

    assert_eq!(
        *operator.fleet.enrollments.lock().unwrap(),
        vec![(
            Enrollment {
                computer_id: id,
                generation: EnrollmentGeneration::new(1),
                pairing_id: PairingId::new_from_uuid(Uuid::from_u128(
                    0x0000_0000_0000_7000_8000_0000_0000_0909
                )),
                device_secret: DeviceSecret::new("secret".to_owned()),
                name: ComputerName::try_new("Ada").unwrap(),
                deployment: crate::domain::fakes::deployment(),
                traceparent: None,
                role: crate::domain::enrollment::ComputerRole::Person,
                guest_secret: None,
            },
            true,
        )]
    );
    let booting = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(booting.state.phase, Phase::Booting);

    assert!(
        operator
            .macrod_connected(HARNESS, true)
            .await
            .unwrap()
            .is_computer()
    );
    let ready = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(ready.state.phase, Phase::Running);
    assert_eq!(ready.harness_id, Some(HARNESS));
    assert_eq!(
        *operator.fleet.calls.lock().unwrap(),
        vec![format!("clear_enrollment {id}")]
    );
}

#[tokio::test]
async fn the_first_connection_gives_the_team_a_default_agent_once() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.run_fleet_effects().await.unwrap();

    // Only the connection that bound the agent says so: it is what tells the
    // runtime to re-read its agents.
    assert_eq!(
        operator.macrod_connected(HARNESS, true).await.unwrap(),
        MacrodConnected::AgentBound
    );
    operator.macrod_disconnected(HARNESS).await.unwrap();
    assert_eq!(
        operator.macrod_connected(HARNESS, true).await.unwrap(),
        MacrodConnected::Computer
    );

    assert_eq!(
        *operator.harnesses.default_agents.lock().unwrap(),
        vec![(id, HARNESS)]
    );
    let ready = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(ready.default_agent_id, Some(DEFAULT_AGENT));
    assert_eq!(ready.status(0, now()).default_agent_id, Some(DEFAULT_AGENT));
}

#[tokio::test]
async fn an_agent_teammates_computer_gets_no_default_coding_agent() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.repo.agents.lock().unwrap().insert(
        id,
        macro_user_id::user_id::MacroUserIdStr::try_from("macro|ada-agent@macro.com".to_owned())
            .unwrap(),
    );
    operator.run_fleet_effects().await.unwrap();

    assert_eq!(
        operator.macrod_connected(HARNESS, true).await.unwrap(),
        MacrodConnected::Computer
    );

    assert!(operator.harnesses.default_agents.lock().unwrap().is_empty());
    let ready = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(ready.state.phase, Phase::Running);
    assert_eq!(ready.default_agent_id, None);
}

/// The agent is a convenience: failing to create it never holds up setup,
/// and a later connection does not try again.
#[tokio::test]
async fn a_failed_default_agent_still_makes_the_computer_ready() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.run_fleet_effects().await.unwrap();
    operator
        .harnesses
        .fail_default_agent
        .store(true, Ordering::SeqCst);

    assert!(
        operator
            .macrod_connected(HARNESS, true)
            .await
            .unwrap()
            .is_computer()
    );
    let ready = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(ready.state.phase, Phase::Running);
    assert!(ready.enrolled_at.is_some());
    assert_eq!(
        *operator.fleet.calls.lock().unwrap(),
        vec![format!("clear_enrollment {id}")]
    );

    operator.macrod_disconnected(HARNESS).await.unwrap();
    assert!(
        operator
            .macrod_connected(HARNESS, true)
            .await
            .unwrap()
            .is_computer()
    );
    assert_eq!(
        *operator.harnesses.default_agents.lock().unwrap(),
        vec![(id, HARNESS)]
    );
}

/// A pool timeout is not the effect's failure: the pass reports storage
/// unavailable, the effect keeps its attempts and runs on the next pass.
#[tokio::test]
async fn a_pool_timeout_never_spends_an_effect_attempt() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    let gets = operator.repo.gets.load(std::sync::atomic::Ordering::SeqCst);
    // The pass's read, the effect's read, then Create's own read times out.
    *operator.repo.unavailable_gets.lock().unwrap() = vec![gets + 3];

    let error = operator.run_fleet_effects().await.unwrap_err();

    assert!(error.is_storage_unavailable(), "{error:?}");
    let effects = operator.repo.effects.lock().unwrap().clone();
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].attempts, 0);
    assert_eq!(
        operator.repo.effect_run_after.lock().unwrap()[&effects[0].id],
        now()
    );
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);
    let booting = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(booting.state.phase, Phase::Booting);
}

#[tokio::test]
async fn an_effect_that_keeps_failing_fails_the_computer() {
    let operator = operator(FakeFleet {
        failures: Mutex::new(MAX_EFFECT_ATTEMPTS),
        ..FakeFleet::default()
    })
    .await;
    let id = paid_computer(&operator).await;

    for _ in 0..MAX_EFFECT_ATTEMPTS {
        operator.repo.effect_run_after.lock().unwrap().clear();
        assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);
    }

    let failed = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(
        failed.state.phase,
        Phase::Crashed {
            restarts: 0,
            retry: None,
        }
    );
    // The page and the buyer's notice go out, then nothing is left to do.
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 0);
}

#[tokio::test]
async fn a_rejected_create_fails_the_computer_without_retrying() {
    let operator = operator(FakeFleet {
        rejects: true,
        ..FakeFleet::default()
    })
    .await;
    let id = paid_computer(&operator).await;

    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);

    let failed = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(
        failed.state.phase,
        Phase::Crashed {
            restarts: 0,
            retry: None,
        }
    );
    let status = failed.status(0, now());
    assert_eq!(
        status.status,
        crate::domain::models::ComputerStatusKind::Failed
    );
    assert_eq!(
        status.failure_reason.as_deref(),
        Some("The computer couldn't be created on the host.")
    );
    // The kind says which setup step stopped, for the setup list to mark.
    assert_eq!(
        status.failure,
        Some(crate::domain::lifecycle::Failure::Create)
    );
    // The page and the buyer's notice go out, then nothing is left to do.
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 0);
}

#[tokio::test]
async fn reconcile_turns_a_missing_instance_into_a_crash_and_removes_orphans() {
    let orphan =
        ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_dead));
    let operator = operator(FakeFleet {
        instances: Mutex::new(vec![FleetInstance {
            computer_id: orphan,
            status: InstanceStatus::Running,
            control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
            created_at: Some(now() - Duration::minutes(11)),
        }]),
        ..FakeFleet::default()
    })
    .await;
    let id = paid_computer(&operator).await;
    {
        let mut computers = operator.repo.computers.lock().unwrap();
        let computer = computers.get_mut(&id).unwrap();
        computer.state = ComputerState {
            phase: Phase::Running,
            macrod_connected: true,
            macrod_misses: 0,
            ..computer.state.clone()
        };
    }

    operator.reconcile().await.unwrap();

    let crashed = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(
        crashed.state.phase,
        Phase::Crashed {
            restarts: 1,
            retry: Some(crate::domain::lifecycle::Retry {
                attempt: 0,
                next_at: now() + Duration::seconds(30),
            }),
        }
    );
    assert_eq!(
        *operator.fleet.calls.lock().unwrap(),
        vec![format!("destroy {orphan}")]
    );
}

#[tokio::test]
async fn retry_of_a_lost_guest_reprovisions_the_same_computer_and_harness() {
    let operator = operator(FakeFleet {
        missing: true,
        ..FakeFleet::default()
    })
    .await;
    let id = paid_computer(&operator).await;
    operator.run_fleet_effects().await.unwrap();
    operator.macrod_connected(HARNESS, true).await.unwrap();
    operator.run_fleet_effects().await.unwrap(); // The ready notice.
    operator
        .repo
        .apply(
            id,
            Event::EffectFailed {
                failure: crate::domain::lifecycle::Failure::Power,
                reason: "guest lost".to_owned(),
            },
            now(),
        )
        .await
        .unwrap();
    operator.run_fleet_effects().await.unwrap(); // PageOperator
    operator
        .repo
        .apply(id, Event::OperatorRetry, now())
        .await
        .unwrap();

    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);
    let lost = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(lost.state.phase, Phase::Provisioning { start: true });
    assert!(!lost.state.macrod_connected);
    assert_eq!(lost.harness_id, Some(HARNESS));
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);
    let recreated = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(recreated.id, id);
    assert_eq!(recreated.harness_id, Some(HARNESS));
    assert_eq!(recreated.state.phase, Phase::Booting);
    {
        let enrollments = operator.fleet.enrollments.lock().unwrap();
        assert_eq!(enrollments.len(), 2);
        assert_ne!(enrollments[0].0.pairing_id, enrollments[1].0.pairing_id);
        assert_ne!(
            enrollments[0].0.device_secret,
            enrollments[1].0.device_secret
        );
        assert_eq!(
            *operator.harnesses.enrollments.lock().unwrap(),
            vec![None, Some(HARNESS)]
        );
    }
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 0);
}

#[tokio::test]
async fn an_operator_retry_restarts_a_computer_that_gave_up_without_marking_it_the_teams() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    {
        let mut computers = operator.repo.computers.lock().unwrap();
        let computer = computers.get_mut(&id).unwrap();
        computer.state = ComputerState {
            phase: Phase::Crashed {
                restarts: 3,
                retry: None,
            },
            retried_by_team: true,
            failure: Some(crate::domain::lifecycle::Failure::Power),
            ..computer.state.clone()
        };
    }

    let status = operator.retry(id).await.unwrap();

    assert_eq!(status.id, id);
    let retried = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(retried.state.phase, Phase::Booting);
    assert!(!retried.state.retried_by_team);
    assert_eq!(retried.state.failure, None);
}

#[tokio::test]
async fn an_operator_retry_refuses_a_running_or_unknown_computer() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    {
        let mut computers = operator.repo.computers.lock().unwrap();
        let computer = computers.get_mut(&id).unwrap();
        computer.state = ComputerState {
            phase: Phase::Running,
            ..computer.state.clone()
        };
    }

    assert!(matches!(
        operator.retry(id).await,
        Err(ComputerError::Rejected(
            crate::domain::lifecycle::Rejected::NotFailed
        ))
    ));
    assert_eq!(
        operator
            .repo
            .get(id)
            .await
            .unwrap()
            .unwrap()
            .into_healthy()
            .unwrap()
            .state
            .phase,
        Phase::Running
    );
    assert!(matches!(
        operator
            .retry(ComputerId::new_from_uuid(Uuid::from_u128(2)))
            .await,
        Err(ComputerError::NotFound)
    ));
}

#[tokio::test]
async fn reconcile_recreates_missing_stopped_or_failed_guests_but_keeps_existing_guests() {
    for phase in [
        Phase::Crashed {
            restarts: 0,
            retry: None,
        },
        Phase::Stopped,
    ] {
        for present in [false, true] {
            let operator = operator(FakeFleet::default()).await;
            let id = paid_computer(&operator).await;
            operator.run_fleet_effects().await.unwrap();
            operator
                .repo
                .computers
                .lock()
                .unwrap()
                .get_mut(&id)
                .unwrap()
                .state
                .phase = phase.clone();
            if present {
                operator
                    .fleet
                    .instances
                    .lock()
                    .unwrap()
                    .push(FleetInstance {
                        computer_id: id,
                        status: InstanceStatus::Stopped,
                        control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                        created_at: Some(now() - Duration::minutes(11)),
                    });
            }
            operator.reconcile().await.unwrap();
            let computer = operator
                .repo
                .get(id)
                .await
                .unwrap()
                .unwrap()
                .into_healthy()
                .unwrap();
            assert_eq!(
                computer.state.phase,
                if present {
                    phase.clone()
                } else {
                    Phase::Provisioning { start: true }
                }
            );
        }
    }
}

#[tokio::test]
async fn a_lost_guest_is_recreated_with_a_fresh_pairing() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.run_fleet_effects().await.unwrap();
    // Connecting happens after the guest claims its approved pairing.
    operator.macrod_connected(HARNESS, true).await.unwrap();
    operator.run_fleet_effects().await.unwrap(); // The ready notice.

    operator.fleet.created.lock().unwrap().remove(&id);
    operator
        .repo
        .apply(id, Event::InstanceLost, now())
        .await
        .unwrap();
    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);

    let recreated = operator
        .repo
        .get(id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(recreated.id, id);
    assert_eq!(recreated.harness_id, Some(HARNESS));
    let enrollments = operator.fleet.enrollments.lock().unwrap();
    assert_eq!(enrollments.len(), 2);
    let first = &enrollments[0].0;
    let replacement = &enrollments[1].0;
    assert_eq!(replacement.computer_id, id);
    assert_eq!(replacement.generation, EnrollmentGeneration::new(2));
    assert_ne!(replacement.pairing_id, first.pairing_id);
    assert_ne!(replacement.device_secret, first.device_secret);
    assert_eq!(
        *operator.harnesses.enrollments.lock().unwrap(),
        vec![None, Some(HARNESS)]
    );
}

#[tokio::test]
async fn reconcile_never_destroys_foreign_recent_or_unknown_age_instances() {
    let operator = operator(FakeFleet {
        instances: Mutex::new(vec![
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(1)),
                status: InstanceStatus::Running,
                control_plane_id: ControlPlaneId::try_new("test-b").unwrap(),
                created_at: Some(now() - Duration::hours(1)),
            },
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(2)),
                status: InstanceStatus::Running,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: Some(now() - Duration::minutes(9)),
            },
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(3)),
                status: InstanceStatus::Running,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: None,
            },
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(4)),
                status: InstanceStatus::Running,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: Some(now() - Duration::minutes(10)),
            },
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(5)),
                status: InstanceStatus::Running,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: Some(now() + Duration::minutes(1)),
            },
        ]),
        ..FakeFleet::default()
    })
    .await;
    operator.reconcile().await.unwrap();
    assert!(operator.fleet.calls.lock().unwrap().is_empty());
}

#[test]
fn control_plane_identity_rejects_missing_or_invalid_values() {
    assert!(ControlPlaneId::try_new("").is_err());
    assert!(ControlPlaneId::try_new(" ").is_err());
    assert!(ControlPlaneId::try_new("test a").is_err());
    assert_eq!(
        ControlPlaneId::try_new("local-test_a").unwrap().as_str(),
        "local-test_a"
    );
}

mod enrollment;

#[tokio::test]
async fn reconcile_keeps_quarantined_guests_and_processes_healthy_computers() {
    for expected in [true, false] {
        let operator = operator(FakeFleet::default()).await;
        let healthy = paid_computer(&operator).await;
        let corrupt = ComputerId::new_from_uuid(Uuid::now_v7());
        {
            let mut computers = operator.repo.computers.lock().unwrap();
            let mut computer = computers.get(&healthy).unwrap().clone();
            computer.state.phase = Phase::Running;
            computers.insert(healthy, computer.clone());
            computer.id = corrupt;
            if !expected {
                computer.state.phase = Phase::Destroying;
            }
            computers.insert(corrupt, computer);
        }
        operator.repo.corrupt_ids.lock().unwrap().push(corrupt);
        operator.repo.events.lock().unwrap().clear();
        *operator.fleet.instances.lock().unwrap() = [healthy, corrupt]
            .into_iter()
            .map(|computer_id| FleetInstance {
                computer_id,
                status: InstanceStatus::Stopped,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: Some(now() - Duration::minutes(11)),
            })
            .collect();

        operator.reconcile().await.unwrap();

        assert_eq!(
            *operator.repo.events.lock().unwrap(),
            vec![(healthy, Event::VmCrashed)]
        );
        assert!(
            operator
                .fleet
                .calls
                .lock()
                .unwrap()
                .iter()
                .all(|call| !call.starts_with("destroy "))
        );
    }
}
