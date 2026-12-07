use firecracker_host_api::Usage;

use super::*;

const MIB: u64 = 1024 * 1024;

fn host_info(limits: Option<HostLimits>) -> HostInfo {
    HostInfo {
        name: "microvm-profile-1".to_owned(),
        firecracker_version: "v1.18.0".to_owned(),
        agent_version: None,
        limits,
        cpus: 32,
        memory_total_bytes: 128 * 1024 * MIB,
        memory_available_bytes: 100 * 1024 * MIB,
        guest_resident_memory_bytes: 20 * 1024 * MIB,
        ksm_shared_bytes: 0,
        network_slots: NetworkSlots {
            total: 128,
            free: 120,
        },
        images: vec![GuestImage::try_new("macro-box/2026-11-17").unwrap()],
        goldens: vec![],
        move_address: None,
    }
}

fn guest(
    computer_id: u128,
    control_plane_id: &str,
    state: PowerState,
    usage: Option<Usage>,
) -> HostComputer {
    HostComputer {
        computer_id: ComputerId::new_from_uuid(Uuid::from_u128(computer_id)),
        control_plane_id: ControlPlaneId::try_new(control_plane_id).unwrap(),
        generation: EnrollmentGeneration::new(1),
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
        enrollment_present: false,
        created_at: "2026-11-17T12:00:00Z".parse().unwrap(),
        usage,
        restore_pending: false,
        last_launch: None,
    }
}

#[tokio::test]
async fn memory_is_the_hosts_resident_memory_its_limits_and_this_control_planes_guests() {
    let (fleet, _agent) = serve(Agent {
        host: Some(Ok(host_info(Some(HostLimits {
            guest_memory_max_bytes: 1000 * MIB,
            squeeze_above_bytes: Some(700 * MIB),
            squeeze_below_bytes: Some(800 * MIB),
            home_disk_gib: vec![68, 168],
        })))),
        computers: Some(Ok(vec![
            guest(
                0x0190_0000_0000_7000_8000_0000_0000_0001,
                "test-a",
                PowerState::Running,
                Some(Usage {
                    resident_memory_bytes: 900 * MIB,
                    private_memory_bytes: 600 * MIB,
                    swap_bytes: Some(100 * MIB),
                    cpu_usage_microseconds: 42,
                }),
            ),
            guest(
                0x0190_0000_0000_7000_8000_0000_0000_0002,
                "test-a",
                PowerState::Hibernated,
                None,
            ),
            guest(
                0x0190_0000_0000_7000_8000_0000_0000_0003,
                "someone-else",
                PowerState::Running,
                None,
            ),
        ])),
        ..Default::default()
    })
    .await;

    let memory = fleet.memory().await.unwrap();

    // 128 GiB total, 100 GiB available.
    assert_eq!(memory.report.resident_memory_mib, 28 * 1024);
    assert_eq!(
        memory.limits,
        HostLimitsState::Enforced(Some(HostAgentLimits {
            guest_memory_max_mib: 1000,
            squeeze_above_mib: 700,
            squeeze_below_mib: 800,
            home_disk_gib: vec![68, 168],
        }))
    );
    assert_eq!(
        memory.guests,
        vec![
            GuestUsage {
                computer_id: COMPUTER_ID,
                hibernated: false,
                private_memory_bytes: Some(600 * MIB),
                swap_bytes: Some(100 * MIB),
                cpu_usage_microseconds: Some(42),
            },
            GuestUsage {
                computer_id: ComputerId::new_from_uuid(Uuid::from_u128(
                    0x0190_0000_0000_7000_8000_0000_0000_0002
                )),
                hibernated: true,
                private_memory_bytes: None,
                swap_bytes: None,
                cpu_usage_microseconds: None,
            },
        ]
    );
}

#[tokio::test]
async fn a_host_never_given_limits_or_given_only_a_ceiling_reports_none() {
    for limits in [
        None,
        Some(HostLimits {
            guest_memory_max_bytes: 1000 * MIB,
            squeeze_above_bytes: None,
            squeeze_below_bytes: None,
            home_disk_gib: vec![68],
        }),
    ] {
        let (fleet, _agent) = serve(Agent {
            host: Some(Ok(host_info(limits.clone()))),
            computers: Some(Ok(vec![])),
            ..Default::default()
        })
        .await;
        assert_eq!(
            fleet.memory().await.unwrap().limits,
            HostLimitsState::Enforced(None),
            "{limits:?}"
        );
    }
}

#[tokio::test]
async fn limits_are_put_in_bytes() {
    let (fleet, agent) = serve(Agent {
        set_host_limits: Some(Ok(())),
        ..Default::default()
    })
    .await;

    fleet
        .set_host_limits(HostAgentLimits {
            guest_memory_max_mib: 1000,
            squeeze_above_mib: 700,
            squeeze_below_mib: 800,
            home_disk_gib: vec![68, 168],
        })
        .await
        .unwrap();

    assert_eq!(
        agent.calls(),
        vec![Call::SetHostLimits(HostLimits {
            guest_memory_max_bytes: 1000 * MIB,
            squeeze_above_bytes: Some(700 * MIB),
            squeeze_below_bytes: Some(800 * MIB),
            home_disk_gib: vec![68, 168],
        })]
    );
}
