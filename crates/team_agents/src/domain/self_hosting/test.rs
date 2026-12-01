use agent_runtime_protocol::domain::schema::v0::{
    ContainerEngine, TeammateRunFailure, TeammateRunState,
};

use super::*;

fn docker_linux() -> TeammateHostReport {
    TeammateHostReport {
        engine: Some(ContainerEngine {
            kind: ContainerEngineKind::Docker,
            version: "29.0.1".to_owned(),
            rootless: false,
        }),
        engines: Vec::new(),
        os: HostOs::Linux,
        arch: HostArch::Amd64,
        cpus: 8,
        memory_mib: 32 * 1024,
        disk_free_mib: Some(200 * 1024),
        problem: None,
        installs: vec![],
    }
}

#[test]
fn a_connected_machine_with_an_engine_and_room_is_eligible() {
    assert_eq!(
        HostEligibility::of(true, Some(&docker_linux())),
        HostEligibility::OK
    );
}

#[test]
fn an_offline_machine_is_ineligible_whatever_it_last_reported() {
    let eligibility = HostEligibility::of(false, Some(&docker_linux()));

    assert!(!eligibility.ok);
    assert_eq!(eligibility.reason, Some(HostIneligibility::Offline));
}

#[test]
fn a_machine_that_never_reported_is_ineligible() {
    assert_eq!(
        HostEligibility::of(true, None).reason,
        Some(HostIneligibility::NotReported)
    );
}

#[test]
fn the_reported_problem_is_the_reason() {
    let report = TeammateHostReport {
        engine: None,
        problem: Some(TeammateHostProblem::EngineUnreachable),
        ..docker_linux()
    };

    assert_eq!(
        HostEligibility::of(true, Some(&report)).reason,
        Some(HostIneligibility::EngineUnreachable)
    );
}

#[test]
fn the_service_checks_the_hardware_floor_again() {
    // macrod said nothing was wrong, but the machine has 4 GiB of memory.
    let report = TeammateHostReport {
        memory_mib: 4 * 1024,
        ..docker_linux()
    };

    let eligibility = HostEligibility::of(true, Some(&report));

    assert_eq!(eligibility.reason, Some(HostIneligibility::BelowFloor));
    assert_eq!(eligibility.resource, Some(FloorResource::Memory));
}

#[test]
fn a_report_without_an_engine_is_ineligible_even_without_a_problem() {
    let report = TeammateHostReport {
        engine: None,
        ..docker_linux()
    };

    assert_eq!(
        HostEligibility::of(true, Some(&report)).reason,
        Some(HostIneligibility::NoEngine)
    );
}

#[test]
fn macos_machines_are_listed_as_experimental_and_unsupported() {
    let host = TeammateHost::new(HostFacts {
        harness_id: HarnessId::new_from_uuid(Uuid::from_u128(1)),
        name: "Laptop".to_owned(),
        connected: true,
        report: Some(TeammateHostReport {
            engines: Vec::new(),
            os: HostOs::Macos,
            arch: HostArch::Arm64,
            ..docker_linux()
        }),
    });

    // Listed, with why it can't host yet: the image is x86-64 Linux only.
    assert!(host.experimental);
    assert_eq!(
        host.eligibility.reason,
        Some(HostIneligibility::UnsupportedPlatform)
    );
}

#[test]
fn a_machine_that_isnt_x86_64_linux_is_unsupported() {
    for (os, arch) in [
        (HostOs::Linux, HostArch::Arm64),
        (HostOs::Macos, HostArch::Amd64),
        (HostOs::Windows, HostArch::Amd64),
    ] {
        let report = TeammateHostReport {
            os,
            arch,
            ..docker_linux()
        };
        let eligibility = HostEligibility::of(true, Some(&report));

        assert_eq!(
            eligibility.reason,
            Some(HostIneligibility::UnsupportedPlatform),
            "{os:?} {arch:?}"
        );
    }
}

#[test]
fn a_machine_that_cant_isolate_a_teammates_network_is_ineligible_for_that_reason() {
    let report = TeammateHostReport {
        problem: Some(TeammateHostProblem::NetworkIsolationUnavailable),
        ..docker_linux()
    };

    assert_eq!(
        HostEligibility::of(true, Some(&report)),
        HostEligibility {
            ok: false,
            reason: Some(HostIneligibility::NetworkIsolationUnavailable),
            resource: None,
        }
    );
    assert_eq!(
        serde_json::to_value(HostIneligibility::NetworkIsolationUnavailable).unwrap(),
        "networkIsolationUnavailable"
    );
}

#[test]
fn a_start_refused_for_network_isolation_is_stored_as_a_failure_and_named_on_the_api() {
    assert_eq!(
        install_state(&TeammateRunState::Failed {
            reason: TeammateRunFailure::NetworkIsolationUnavailable
        }),
        (
            InstallRunState::Failed,
            Some(InstallFailure::NetworkIsolationUnavailable)
        )
    );
    assert_eq!(
        InstallFailure::NetworkIsolationUnavailable.as_ref(),
        "network_isolation_unavailable"
    );
    assert_eq!(
        serde_json::to_value(InstallFailure::NetworkIsolationUnavailable).unwrap(),
        "networkIsolationUnavailable"
    );
}

#[test]
fn the_hosts_list_shows_every_installed_engine_and_whether_it_isolates() {
    use agent_runtime_protocol::domain::schema::v0::{
        EngineIsolation, InstalledEngine, IsolationProblem,
    };
    let report = TeammateHostReport {
        engines: vec![
            InstalledEngine {
                kind: ContainerEngineKind::Docker,
                version: Some("29.0.1".to_owned()),
                rootless: false,
                isolation: EngineIsolation::Unavailable {
                    reason: IsolationProblem::GuardRefused,
                },
            },
            InstalledEngine {
                kind: ContainerEngineKind::Podman,
                version: None,
                rootless: true,
                isolation: EngineIsolation::NotProbed,
            },
        ],
        ..docker_linux()
    };

    assert_eq!(
        serde_json::to_value(HostReport::from(&report)).unwrap()["engines"],
        serde_json::json!([
            {
                "kind": "docker",
                "version": "29.0.1",
                "rootless": false,
                "isolation": {"state": "unavailable", "reason": "guardRefused"}
            },
            {
                "kind": "podman",
                "version": null,
                "rootless": true,
                "isolation": {"state": "notProbed"}
            }
        ])
    );
}
