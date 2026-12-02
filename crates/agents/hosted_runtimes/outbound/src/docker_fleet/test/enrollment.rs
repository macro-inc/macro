use super::*;
use hosted_runtimes_core::enrollment::DeviceSecret;
use hosted_runtimes_core::models::ComputerName;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering},
};

#[derive(Debug)]
struct FakeDocker {
    exists: bool,
    calls: Mutex<Vec<String>>,
}

impl DockerCommand for FakeDocker {
    fn run(&self, command: &str, args: &[String]) -> Result<String, DockerFleetError> {
        self.calls.lock().unwrap().push(command.to_owned());
        assert!(!args.iter().any(|arg| arg.contains("fixture-pairing-value")));
        if command == "create" {
            assert!(args.iter().any(|arg| arg == "--cpus=6"));
            assert!(args.windows(2).any(|args| args == ["--memory", "12g"]));
            assert!(!args.iter().any(|arg| arg.starts_with("--cpuset")));
        }
        Ok(match command {
            "ps" if self.exists => "running".to_owned(),
            "ps" => String::new(),
            "inspect" => "test-a\t1\t00000000-0000-0000-0000-000000000001\t2026-11-05T10:00:00+00:00\tfixture-image\n".to_owned(),
            "create" | "start" | "restart" | "stop" | "exec" | "volume" => String::new(),
            _ => panic!("unexpected Docker command"),
        })
    }
}

struct TestEnrollment {
    claimed: bool,
    calls: AtomicU32,
}

impl FleetEnrollment for TestEnrollment {
    async fn claimed(&self, pairing: PairingId) -> Result<bool, EnrollmentIssueError> {
        assert_eq!(pairing, PairingId::new_from_uuid(Uuid::from_u128(1)));
        Ok(self.claimed)
    }

    async fn issue(&self) -> Result<Enrollment, EnrollmentIssueError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Enrollment {
            computer_id: COMPUTER_ID,
            generation: EnrollmentGeneration::new(1),
            pairing_id: PairingId::new_from_uuid(Uuid::from_u128(1)),
            device_secret: DeviceSecret::new("fixture-pairing-value".to_owned()),
            name: ComputerName::try_new("Fixture computer").unwrap(),
            deployment: hosted_runtimes_core::fakes::deployment(),
            traceparent: None,
            role: hosted_runtimes_core::enrollment::ComputerRole::Person,
        })
    }
}

#[tokio::test]
async fn docker_create_replays_refresh_unclaimed_enrollment_without_rebooting() {
    for (exists, claimed, expected_issue_calls, expected_commands) in [
        (false, false, 1, vec!["ps", "create", "start"]),
        (true, false, 1, vec!["ps", "inspect", "exec"]),
        (true, true, 0, vec!["ps", "inspect"]),
    ] {
        let root = tempfile::tempdir().unwrap();
        let runner = Arc::new(FakeDocker {
            exists,
            calls: Mutex::new(Vec::new()),
        });
        let mut fleet = DockerFleet::new(
            DockerFleetConfig {
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                images: GuestImages {
                    regular: GuestImage::try_new("fixture-image").unwrap(),
                    agent: GuestImage::try_new("macro-box-agent:latest").unwrap(),
                },
                network: "fixture-network".to_owned(),
                enrollment_dir: root.path().to_owned(),
                host_name: hosted_runtimes_core::models::HostName::try_new("fixture-host").unwrap(),
                memory_gb: 31,
            },
            Environment::Local,
        )
        .unwrap();
        fleet.command = Some(runner.clone());
        if claimed {
            let directory = fleet.enrollment_dir(COMPUTER_ID);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(
                directory.join(ENROLLMENT_FILE),
                "fixture-existing-enrollment",
            )
            .unwrap();
        }
        let computer = Computer {
            id: COMPUTER_ID,
            team_id: Uuid::nil(),
            name: ComputerName::try_new("Fixture computer").unwrap(),
            size: hosted_runtimes_core::size::ComputerSize::Standard,
            resources: hosted_runtimes_core::size::ComputerResources {
                vcpus: hosted_runtimes_core::size::Vcpus::new(6),
                memory_gib: hosted_runtimes_core::size::MemoryGib::new(12),
                disk_gib: hosted_runtimes_core::size::DiskGib::new(100),
            },
            catalog_entry: hosted_runtimes_core::size::CatalogEntryId::try_new(
                "standard@2026-11".to_owned(),
            )
            .unwrap(),
            funding: hosted_runtimes_core::models::Funding::Comped {
                reason: "fixture".to_owned(),
            },
            host: hosted_runtimes_core::ids::HostId::new(Uuid::nil()),
            state: hosted_runtimes_core::fakes::state(
                hosted_runtimes_core::lifecycle::Phase::Provisioning { start: true },
            ),
            harness_id: None,
            created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
            created_at: Utc::now(),
            enrolled_at: None,
            hibernated_at: None,
            setup_completed_at: None,
            default_agent_id: None,
            image: None,
            enrollment_generation: EnrollmentGeneration::new(if exists { 1 } else { 0 }),
        };
        let source = TestEnrollment {
            claimed,
            calls: AtomicU32::new(0),
        };
        let image = fleet
            .create(&computer, EnrollmentGeneration::new(1), &source, true)
            .await
            .unwrap();
        assert_eq!(image.as_str(), "fixture-image");
        assert_eq!(source.calls.load(Ordering::SeqCst), expected_issue_calls);
        assert_eq!(*runner.calls.lock().unwrap(), expected_commands);
        let file = fleet.enrollment_dir(COMPUTER_ID).join(ENROLLMENT_FILE);
        if claimed {
            assert_eq!(
                std::fs::read_to_string(file).unwrap(),
                "fixture-existing-enrollment"
            );
        } else {
            assert!(
                std::fs::read_to_string(&file)
                    .unwrap()
                    .contains("fixture-pairing-value")
            );
            assert_eq!(
                std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
}

#[derive(Debug, Default)]
struct RecordingDocker {
    calls: Mutex<Vec<Vec<String>>>,
}

impl DockerCommand for RecordingDocker {
    fn run(&self, _command: &str, args: &[String]) -> Result<String, DockerFleetError> {
        self.calls.lock().unwrap().push(args.to_vec());
        Ok(match args[0].as_str() {
            "ps" => "running".to_owned(),
            "inspect" => "test-a\t1\t00000000-0000-0000-0000-000000000001\t2026-11-05T10:00:00+00:00\tmacro-box:2026-11-01\n".to_owned(),
            _ => String::new(),
        })
    }
}

#[tokio::test]
async fn docker_destroy_removes_the_container_then_its_volumes() {
    let root = tempfile::tempdir().unwrap();
    let runner = Arc::new(RecordingDocker::default());
    let mut fleet = DockerFleet::new(
        DockerFleetConfig {
            control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
            images: GuestImages {
                regular: GuestImage::try_new("macro-box:2026-11-01").unwrap(),
                agent: GuestImage::try_new("macro-box-agent:latest").unwrap(),
            },
            network: "fixture-network".to_owned(),
            enrollment_dir: root.path().to_owned(),
            host_name: hosted_runtimes_core::models::HostName::try_new("fixture-host").unwrap(),
            memory_gb: 31,
        },
        Environment::Local,
    )
    .unwrap();
    fleet.command = Some(runner.clone());
    fleet.destroy(COMPUTER_ID).await.unwrap();
    assert_eq!(
        *runner.calls.lock().unwrap(),
        [remove_args(COMPUTER_ID), remove_volumes_args(COMPUTER_ID)]
    );
}

/// A daemon without the container, recording what `docker create` was given.
#[derive(Debug, Default)]
struct EmptyDocker {
    created: Mutex<Vec<String>>,
}

impl DockerCommand for EmptyDocker {
    fn run(&self, command: &str, args: &[String]) -> Result<String, DockerFleetError> {
        if command == "create" {
            *self.created.lock().unwrap() = args.to_vec();
        }
        Ok(String::new())
    }
}

struct AgentEnrollment {
    agent: bool,
}

impl FleetEnrollment for AgentEnrollment {
    async fn claimed(&self, _: PairingId) -> Result<bool, EnrollmentIssueError> {
        Ok(false)
    }

    async fn issue(&self) -> Result<Enrollment, EnrollmentIssueError> {
        Ok(hosted_runtimes_core::fakes::enrollment(
            COMPUTER_ID,
            self.agent,
        ))
    }
}

#[tokio::test]
async fn an_agent_computer_is_created_and_recreated_from_the_agent_image() {
    // First creation, then a recreation after the guest was lost (a newer
    // generation of a computer that already records the image it ran).
    for (agent, generation, recorded, expected) in [
        (true, 1, None, "macro-box-agent:latest"),
        (
            true,
            2,
            Some("macro-box-agent:latest"),
            "macro-box-agent:latest",
        ),
        (false, 1, None, "macro-box:latest"),
        (false, 2, Some("macro-box:latest"), "macro-box:latest"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let runner = Arc::new(EmptyDocker::default());
        let mut fleet = DockerFleet::new(
            DockerFleetConfig {
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                images: GuestImages {
                    regular: GuestImage::try_new("macro-box:latest").unwrap(),
                    agent: GuestImage::try_new("macro-box-agent:latest").unwrap(),
                },
                network: "fixture-network".to_owned(),
                enrollment_dir: root.path().to_owned(),
                host_name: hosted_runtimes_core::models::HostName::try_new("fixture-host").unwrap(),
                memory_gb: 31,
            },
            Environment::Local,
        )
        .unwrap();
        fleet.command = Some(runner.clone());
        let computer = Computer {
            id: COMPUTER_ID,
            team_id: Uuid::nil(),
            name: ComputerName::try_new("Fixture computer").unwrap(),
            size: hosted_runtimes_core::size::ComputerSize::Standard,
            resources: hosted_runtimes_core::size::ComputerResources {
                vcpus: hosted_runtimes_core::size::Vcpus::new(4),
                memory_gib: hosted_runtimes_core::size::MemoryGib::new(8),
                disk_gib: hosted_runtimes_core::size::DiskGib::new(100),
            },
            catalog_entry: hosted_runtimes_core::size::CatalogEntryId::try_new(
                "standard@2026-11".to_owned(),
            )
            .unwrap(),
            funding: hosted_runtimes_core::models::Funding::Comped {
                reason: "fixture".to_owned(),
            },
            host: hosted_runtimes_core::ids::HostId::new(Uuid::nil()),
            state: hosted_runtimes_core::fakes::state(
                hosted_runtimes_core::lifecycle::Phase::Provisioning { start: true },
            ),
            harness_id: None,
            created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
            created_at: Utc::now(),
            enrolled_at: None,
            hibernated_at: None,
            setup_completed_at: None,
            default_agent_id: None,
            image: recorded.map(|image| GuestImage::try_new(image).unwrap()),
            enrollment_generation: EnrollmentGeneration::new(generation),
        };

        let image = fleet
            .create(
                &computer,
                EnrollmentGeneration::new(generation),
                &AgentEnrollment { agent },
                true,
            )
            .await
            .unwrap();

        assert_eq!(image.as_str(), expected);
        let created = runner.created.lock().unwrap();
        assert_eq!(created.last().map(String::as_str), Some(expected));
        assert!(created.contains(&format!("{IMAGE_LABEL}={expected}")));
    }
}
