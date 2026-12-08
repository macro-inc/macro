use super::*;
use uuid::Uuid;

const COMPUTER_ID: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0001));

fn config() -> DockerFleetConfig {
    DockerFleetConfig {
        control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
        network: "macro_services".to_owned(),
        enrollment_dir: PathBuf::from("/var/lib/macro/enrollments"),
        host_name: hosted_runtimes_core::models::HostName::try_new("docker-local").unwrap(),
        memory_gb: 64,
    }
}

#[test]
fn create_runs_systemd_with_the_enrollment_directory_mounted_read_only() {
    let spec = CreateSpec {
        generation: EnrollmentGeneration::new(1),
        pairing_id: Some(PairingId::new_from_uuid(Uuid::from_u128(1))),
        control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
        created_at: "2026-11-05T10:00:00Z".parse().unwrap(),
        image: GuestImage::try_new("macro-box:latest").unwrap(),
        network: "macro_services".to_owned(),
        computer_id: COMPUTER_ID,
        memory_gb: 8,
        vcpus: 4,
        enrollment_dir: PathBuf::from(
            "/var/lib/macro/enrollments/01900000-0000-7000-8000-000000000001",
        ),
    };

    assert_eq!(
        create_args(&spec),
        [
            "create",
            "--name",
            "macro-computer-01900000-0000-7000-8000-000000000001",
            "--hostname",
            "macro-computer-01900000-0000-7000-8000-000000000001",
            "--label",
            "macro.computer_id=01900000-0000-7000-8000-000000000001",
            "--label",
            "macro.control_plane=test-a",
            "--label",
            "macro.created_at=2026-11-05T10:00:00+00:00",
            "--label",
            "macro.enrollment_generation=1",
            "--label",
            "macro.pairing_id=00000000-0000-0000-0000-000000000001",
            "--label",
            "macro.image=macro-box:latest",
            "--network",
            "macro_services",
            "--memory",
            "8g",
            "--cpus=4",
            "--privileged",
            "--cgroupns=private",
            "--tmpfs",
            "/run",
            "--tmpfs",
            "/run/lock",
            "--mount",
            "type=bind,source=/var/lib/macro/enrollments/01900000-0000-7000-8000-000000000001,target=/run/macro,readonly",
            "--mount",
            "type=volume,source=macro-computer-01900000-0000-7000-8000-000000000001-home,target=/home,volume-label=macro.computer_id=01900000-0000-7000-8000-000000000001,volume-label=macro.control_plane=test-a",
            "--mount",
            "type=volume,source=macro-computer-01900000-0000-7000-8000-000000000001-macrod,target=/var/lib/macrod,volume-label=macro.computer_id=01900000-0000-7000-8000-000000000001,volume-label=macro.control_plane=test-a",
            "macro-box:latest",
        ]
    );
}

#[test]
fn verbs_name_the_computer_container() {
    assert_eq!(
        verb_args("pause", COMPUTER_ID),
        [
            "pause",
            "macro-computer-01900000-0000-7000-8000-000000000001"
        ]
    );
}

#[test]
fn remove_forces_so_a_missing_container_is_not_an_error() {
    assert_eq!(
        remove_args(COMPUTER_ID),
        [
            "rm",
            "--force",
            "--volumes",
            "macro-computer-01900000-0000-7000-8000-000000000001"
        ]
    );
}

#[test]
fn volume_removal_names_both_volumes_and_tolerates_missing_ones() {
    assert_eq!(
        remove_volumes_args(COMPUTER_ID),
        [
            "volume",
            "rm",
            "--force",
            "macro-computer-01900000-0000-7000-8000-000000000001-home",
            "macro-computer-01900000-0000-7000-8000-000000000001-macrod",
        ]
    );
}

#[test]
fn labels_keep_the_identity_a_rebuild_reuses() {
    assert_eq!(
        ContainerLabels::parse(
            "test-a\t3\t00000000-0000-0000-0000-000000000001\t2026-11-05T10:00:00+00:00\tmacro-box:2026-11-10"
        )
        .unwrap(),
        ContainerLabels {
            control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
            generation: EnrollmentGeneration::new(3),
            pairing_id: Some(PairingId::new_from_uuid(Uuid::from_u128(1))),
            created_at: "2026-11-05T10:00:00Z".parse().unwrap(),
            image: GuestImage::try_new("macro-box:2026-11-10").unwrap(),
        }
    );
    // An agent's computer has no pairing label.
    assert_eq!(
        ContainerLabels::parse("test-a\t3\t\t2026-11-05T10:00:00+00:00\tmacro-box:2026-11-10")
            .unwrap()
            .pairing_id,
        None
    );
    // A container from before images were labelled.
    assert!(
        ContainerLabels::parse(
            "test-a\t3\t00000000-0000-0000-0000-000000000001\t2026-11-05T10:00:00+00:00\t<no value>"
        )
        .is_err()
    );
}

#[test]
fn state_lookup_includes_stopped_containers() {
    assert_eq!(
        state_args(COMPUTER_ID),
        [
            "ps",
            "--all",
            "--filter",
            "label=macro.computer_id=01900000-0000-7000-8000-000000000001",
            "--format",
            "{{.State}}",
        ]
    );
}

#[test]
fn listing_prints_the_computer_id_label_and_state() {
    assert_eq!(
        list_args(
            "macro_services",
            &ControlPlaneId::try_new("test-a").unwrap()
        ),
        [
            "ps",
            "--all",
            "--filter",
            "label=macro.computer_id",
            "--filter",
            "network=macro_services",
            "--filter",
            "label=macro.control_plane=test-a",
            "--format",
            "{{.Label \"macro.computer_id\"}}\t{{.State}}\t{{.Label \"macro.control_plane\"}}\t{{.Label \"macro.created_at\"}}",
        ]
    );
}

struct DockerFixtures(Vec<String>);

impl Drop for DockerFixtures {
    fn drop(&mut self) {
        for name in &self.0 {
            let result = std::process::Command::new("docker")
                .args(["rm", "--force", name])
                .output();
            if !result.is_ok_and(|output| output.status.success()) {
                eprintln!("could not remove Docker fixture {name}");
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires a local Docker daemon with macro-box:latest loaded"]
async fn listing_cannot_expose_another_fleets_containers_to_reconciliation() {
    let own = ComputerId::new_from_uuid(Uuid::now_v7());
    let other = ComputerId::new_from_uuid(Uuid::now_v7());
    let mut fixtures = DockerFixtures(Vec::new());
    for (id, network) in [(own, "none"), (other, "host")] {
        let name = format!("fleet-isolation-test-{id}");
        fixtures.0.push(name.clone());
        docker(
            "create",
            &[
                "create".to_owned(),
                "--name".to_owned(),
                name,
                "--network".to_owned(),
                network.to_owned(),
                "--label".to_owned(),
                format!("{COMPUTER_ID_LABEL}={id}"),
                "--label".to_owned(),
                "macro.control_plane=test-a".to_owned(),
                "macro-box:latest".to_owned(),
            ],
        )
        .await
        .unwrap();
    }

    let fleet = DockerFleet::new(
        DockerFleetConfig {
            network: "none".to_owned(),
            ..config()
        },
        Environment::Local,
    )
    .unwrap();
    let listed = fleet.instances().await.unwrap();

    assert!(
        listed
            .iter()
            .any(|instance| instance.computer_id == own
                && instance.status == InstanceStatus::Stopped)
    );
    assert!(!listed.iter().any(|instance| instance.computer_id == other));
}

#[test]
fn listing_maps_docker_states_to_instance_statuses() {
    let output = "01900000-0000-7000-8000-000000000001\trunning\ttest-a\t2026-11-05T10:00:00Z\n\
                  01900000-0000-7000-8000-000000000002\trestarting\ttest-a\t2026-11-05T10:00:00Z\n\
                  01900000-0000-7000-8000-000000000003\texited\ttest-a\t2026-11-05T10:00:00Z\n\
                  01900000-0000-7000-8000-000000000004\tcreated\ttest-a\t2026-11-05T10:00:00Z\n";

    assert_eq!(
        parse_instances(output, &ControlPlaneId::try_new("test-a").unwrap()).unwrap(),
        [
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(
                    0x0190_0000_0000_7000_8000_0000_0000_0001
                )),
                status: InstanceStatus::Running,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: Some("2026-11-05T10:00:00Z".parse().unwrap()),
            },
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(
                    0x0190_0000_0000_7000_8000_0000_0000_0002
                )),
                status: InstanceStatus::Running,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: Some("2026-11-05T10:00:00Z".parse().unwrap()),
            },
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(
                    0x0190_0000_0000_7000_8000_0000_0000_0003
                )),
                status: InstanceStatus::Stopped,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: Some("2026-11-05T10:00:00Z".parse().unwrap()),
            },
            FleetInstance {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(
                    0x0190_0000_0000_7000_8000_0000_0000_0004
                )),
                status: InstanceStatus::Stopped,
                control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
                created_at: Some("2026-11-05T10:00:00Z".parse().unwrap()),
            },
        ]
    );
}

#[test]
fn listing_rejects_an_unknown_state() {
    let output =
        "01900000-0000-7000-8000-000000000001\thibernating\ttest-a\t2026-11-05T10:00:00Z\n";

    assert!(matches!(
        parse_instances(output, &ControlPlaneId::try_new("test-a").unwrap()),
        Err(DockerFleetError::Malformed(_))
    ));
}

#[test]
fn the_fleet_refuses_every_environment_but_local() {
    assert!(DockerFleet::new(config(), Environment::Local).is_ok());
    assert!(matches!(
        DockerFleet::new(config(), Environment::Develop),
        Err(DockerFleetError::NotLocal(Environment::Develop))
    ));
    assert!(matches!(
        DockerFleet::new(config(), Environment::Production),
        Err(DockerFleetError::NotLocal(Environment::Production))
    ));
}

#[tokio::test]
async fn the_host_registers_with_its_configured_capacity() {
    let fleet = DockerFleet::new(config(), Environment::Local).unwrap();

    let registration = fleet.host().await.unwrap();
    assert_eq!(
        (registration.name.as_str(), registration.memory_gb),
        ("docker-local", 64)
    );
    assert!(registration.vcpus > 0);
}

#[test]
fn only_a_missing_container_is_classified_as_lost() {
    for command in ["start", "restart", "unpause", "pause", "stop"] {
        assert!(
            DockerFleetError::Command {
                command: command.to_owned(),
                status: 1,
                stderr: format!(
                    "Error response from daemon: No such container: {}",
                    container_name(COMPUTER_ID)
                ),
            }
            .is_missing()
        );
        assert!(
            !DockerFleetError::Command {
                command: command.to_owned(),
                status: 1,
                stderr: "Cannot connect to the Docker daemon".to_owned(),
            }
            .is_missing()
        );
    }
}

#[test]
fn listing_ignores_foreign_and_unlabelled_instances() {
    let output = "not-ours\tunknown\ttest-b\tinvalid\nlegacy\tunknown\t\t\n01900000-0000-7000-8000-000000000001\trunning\ttest-a\tinvalid\n";
    assert_eq!(
        parse_instances(output, &ControlPlaneId::try_new("test-a").unwrap()).unwrap(),
        vec![FleetInstance {
            computer_id: COMPUTER_ID,
            status: InstanceStatus::Running,
            control_plane_id: ControlPlaneId::try_new("test-a").unwrap(),
            created_at: None,
        }]
    );
}

mod enrollment;
mod exec;

#[test]
fn memory_usage_reads_the_used_half_of_a_stats_cell() {
    assert_eq!(
        memory_usage_bytes("512MiB / 15.5GiB"),
        Some(512 * 1024 * 1024)
    );
    assert_eq!(memory_usage_bytes("1.5GiB / 31.2GiB"), Some(1_610_612_736));
    assert_eq!(memory_usage_bytes("900kB / 2GB"), Some(900_000));
    assert_eq!(memory_usage_bytes("12B / 1GiB"), Some(12));
    assert_eq!(memory_usage_bytes("-- / --"), None);
}
