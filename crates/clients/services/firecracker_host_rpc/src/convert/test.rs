use chrono::{DateTime, Utc};
use firecracker_host_api::exec::ExecRequest;
use firecracker_host_api::moves::{
    AdoptComputer, ExpectMove, MoveHolding, MoveTicket, Replicate, Replication, ReplicationState,
};
use firecracker_host_api::{
    Computer, ComputerId, ComputerResources, ComputerRole, ControlPlaneId, CreateComputer,
    DiskBackend, EnrollmentDocument, EnrollmentGeneration, GoldenImage, GoldenKey, GoldenState,
    GoldenUsage, GuestImage, HostInfo, HostLimits, ImageFileDigest, ImageFileName, ImageFileSource,
    ImageState, LaunchSource, LaunchTimings, NetworkSlots, PairingId, PowerState,
    ReplaceSystemDisk, SetEnrollment, Sha256Digest, SourceUrl, StageImage, StagedImage, Usage,
};
use macro_rpc::convert::ConversionError;
use pretty_assertions::assert_eq;

use super::{ExecMessage, action};
use crate::generated as proto;
use crate::service::{ExecInput, ExecOutput};

const COMPUTER_ID: &str = "0195f1a2-0000-7000-8000-000000000001";
const PAIRING_ID: &str = "0195f1a2-0000-7000-8000-000000000002";
const DIGEST: &str = "ab00000000000000000000000000000000000000000000000000000000000000";

fn computer_id() -> ComputerId {
    ComputerId::parse_uuid_str(COMPUTER_ID).unwrap()
}

fn time(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn computer() -> Computer {
    Computer {
        computer_id: computer_id(),
        control_plane_id: ControlPlaneId::try_new("dev").unwrap(),
        generation: EnrollmentGeneration::new(3),
        pairing_id: Some(PairingId::parse_uuid_str(PAIRING_ID).unwrap()),
        image: GuestImage::try_new("macro-box/2026-11-24").unwrap(),
        previous_image: Some(GuestImage::try_new("macro-box/2026-11-17").unwrap()),
        role: ComputerRole::Agent,
        resources: ComputerResources {
            vcpus: 4,
            memory_mib: 8192,
            root_disk_gib: 40,
            home_disk_gib: 20,
        },
        state: PowerState::Paused,
        enrollment_present: true,
        created_at: time("2026-11-17T12:00:00.123456789Z"),
        usage: Some(Usage {
            resident_memory_bytes: 1_000,
            private_memory_bytes: 500,
            swap_bytes: None,
            cpu_usage_microseconds: 42,
        }),
        restore_pending: true,
        last_launch: Some(LaunchTimings {
            source: LaunchSource::Hibernation,
            disk_backend: DiskBackend::ZfsDatasetClone,
            disks_ms: 1,
            queue_ms: 2,
            jail_ms: 3,
            jailer_ms: 4,
            snapshot_load_ms: Some(5),
            drives_patch_ms: None,
            mmds_ms: Some(7),
            resume_ms: 8,
            guest_agent_ms: Some(9),
            macro_restore_ms: Some(10),
            macro_restore_attempts: Some(2),
            total_ms: 60,
            lock_wait_ms: None,
            create_disks_ms: Some(12),
            create_record_ms: None,
            other_ms: Some(11),
        }),
    }
}

#[test]
fn a_computer_survives_the_round_trip() {
    let wire = proto::Computer::from(computer());

    assert_eq!(Computer::try_from(wire), Ok(computer()));
}

#[test]
fn a_computer_without_its_required_parts_is_refused() {
    let without_resources = proto::Computer {
        resources: None,
        ..computer().into()
    };
    let unspecified_state = proto::Computer {
        state: proto::PowerState::Unspecified.into(),
        ..computer().into()
    };
    let unknown_role = proto::Computer {
        role: 9,
        ..computer().into()
    };
    let bad_id = proto::Computer {
        computer_id: "computer-1".to_owned(),
        ..computer().into()
    };
    let too_many_vcpus = proto::Computer {
        resources: Some(proto::ComputerResources {
            vcpus: 300,
            memory_mib: 1,
            root_disk_gib: 1,
            home_disk_gib: 1,
        }),
        ..computer().into()
    };

    assert_eq!(
        Computer::try_from(without_resources),
        Err(ConversionError::Missing { field: "resources" })
    );
    assert_eq!(
        Computer::try_from(unspecified_state),
        Err(ConversionError::Missing { field: "state" })
    );
    assert!(matches!(
        Computer::try_from(unknown_role),
        Err(ConversionError::Invalid { field: "role", .. })
    ));
    assert!(matches!(
        Computer::try_from(bad_id),
        Err(ConversionError::Invalid {
            field: "computer_id",
            ..
        })
    ));
    assert!(matches!(
        Computer::try_from(too_many_vcpus),
        Err(ConversionError::Invalid { field: "vcpus", .. })
    ));
}

fn host() -> HostInfo {
    let key = GoldenKey {
        image: GuestImage::try_new("macro-box/2026-11-24").unwrap(),
        vcpus: 2,
        memory_mib: 2048,
    };
    HostInfo {
        name: "fc-1".to_owned(),
        firecracker_version: "v1.18.0".to_owned(),
        agent_version: Some("abc123".to_owned()),
        limits: Some(
            HostLimits::new(64 << 30, Some(40 << 30), Some(50 << 30), vec![10, 50]).unwrap(),
        ),
        cpus: 192,
        memory_total_bytes: 1 << 40,
        memory_available_bytes: 1 << 39,
        guest_resident_memory_bytes: 1 << 38,
        ksm_shared_bytes: 0,
        network_slots: NetworkSlots {
            total: 128,
            free: 100,
        },
        images: vec![GuestImage::try_new("macro-box/2026-11-24").unwrap()],
        goldens: vec![
            GoldenImage {
                key: key.clone(),
                state: GoldenState::Building,
            },
            GoldenImage {
                key: key.clone(),
                state: GoldenState::Ready {
                    created_at: time("2026-11-24T08:00:00Z"),
                },
            },
            GoldenImage {
                key,
                state: GoldenState::Failed {
                    message: "boot timed out".to_owned(),
                },
            },
        ],
        move_address: Some("10.88.0.2:8446".to_owned()),
    }
}

#[test]
fn golden_usage_survives_the_round_trip_and_one_without_its_golden_is_refused() {
    let usage = GoldenUsage {
        key: GoldenKey {
            image: GuestImage::try_new("macro-box/2026-11-24").unwrap(),
            vcpus: 2,
            memory_mib: 2048,
        },
        state: GoldenState::Failed {
            message: "boot timed out".to_owned(),
        },
        clones: 3,
        computers: 1,
    };
    let without_golden = proto::GoldenUsage {
        golden: None,
        ..usage.clone().into()
    };

    assert_eq!(
        GoldenUsage::try_from(proto::GoldenUsage::from(usage.clone())),
        Ok(usage)
    );
    assert_eq!(
        GoldenUsage::try_from(without_golden),
        Err(ConversionError::Missing { field: "golden" })
    );
}

#[test]
fn a_golden_key_out_of_range_or_with_a_bad_image_is_refused() {
    let key = proto::GoldenKey {
        image: "macro-box/2026-11-24".to_owned(),
        vcpus: 2,
        memory_mib: 2048,
    };
    let too_many_vcpus = proto::GoldenKey {
        vcpus: 256,
        ..key.clone()
    };
    let bad_image = proto::GoldenKey {
        image: "macro box".to_owned(),
        ..key.clone()
    };

    assert!(GoldenKey::try_from(key).is_ok());
    assert!(matches!(
        GoldenKey::try_from(too_many_vcpus),
        Err(ConversionError::Invalid { field: "vcpus", .. })
    ));
    assert!(matches!(
        GoldenKey::try_from(bad_image),
        Err(ConversionError::Invalid {
            field: "key.image",
            ..
        })
    ));
}

#[test]
fn a_host_survives_the_round_trip() {
    let wire = proto::Host::from(host());

    assert_eq!(HostInfo::try_from(wire), Ok(host()));
}

#[test]
fn a_host_without_limits_survives_the_round_trip() {
    let host = HostInfo {
        limits: None,
        move_address: None,
        agent_version: None,
        ..host()
    };

    assert_eq!(
        HostInfo::try_from(proto::Host::from(host.clone())),
        Ok(host)
    );
}

#[test]
fn a_host_with_inverted_limits_or_no_slots_is_refused() {
    let inverted = proto::Host {
        limits: Some(proto::HostLimits {
            guest_memory_max_bytes: 1,
            squeeze_above_bytes: Some(10),
            squeeze_below_bytes: Some(5),
            home_disk_gib: vec![],
        }),
        ..host().into()
    };
    let without_slots = proto::Host {
        network_slots: None,
        ..host().into()
    };
    let golden_without_state = proto::Host {
        goldens: vec![proto::GoldenImage {
            key: Some(proto::GoldenKey {
                image: "macro-box/2026-11-24".to_owned(),
                vcpus: 2,
                memory_mib: 2048,
            }),
            state: None,
        }],
        ..host().into()
    };

    assert!(matches!(
        HostInfo::try_from(inverted),
        Err(ConversionError::Invalid {
            field: "limits",
            ..
        })
    ));
    assert_eq!(
        HostInfo::try_from(without_slots),
        Err(ConversionError::Missing {
            field: "network_slots"
        })
    );
    assert_eq!(
        HostInfo::try_from(golden_without_state),
        Err(ConversionError::Missing { field: "state" })
    );
}

fn create() -> CreateComputer {
    CreateComputer {
        control_plane_id: ControlPlaneId::try_new("dev").unwrap(),
        generation: EnrollmentGeneration::new(1),
        pairing_id: Some(PairingId::parse_uuid_str(PAIRING_ID).unwrap()),
        image: GuestImage::try_new("macro-box/2026-11-24").unwrap(),
        role: ComputerRole::Person,
        resources: ComputerResources {
            vcpus: 2,
            memory_mib: 2048,
            root_disk_gib: 32,
            home_disk_gib: 10,
        },
        enrollment: EnrollmentDocument(serde_json::json!({"deviceSecret": "s3cret"})),
        start: true,
        return_when_resumed: true,
    }
}

#[test]
fn a_create_survives_the_round_trip_and_bad_enrollment_json_is_refused_without_its_text() {
    let wire = super::create_computer_request(computer_id(), create());
    let malformed = proto::CreateComputerRequest {
        enrollment_json: b"{\"deviceSecret\": \"s3c".to_vec(),
        ..wire.clone()
    };

    let error = <(ComputerId, CreateComputer)>::try_from(malformed).unwrap_err();

    assert_eq!(
        <(ComputerId, CreateComputer)>::try_from(wire),
        Ok((computer_id(), create()))
    );
    assert_eq!(
        error,
        ConversionError::Invalid {
            field: "enrollment_json",
            reason: "Eof JSON".to_owned(),
        }
    );
}

#[test]
fn an_enrollment_and_a_system_disk_survive_the_round_trip() {
    let set = SetEnrollment {
        generation: EnrollmentGeneration::new(4),
        pairing_id: Some(PairingId::parse_uuid_str(PAIRING_ID).unwrap()),
        enrollment: EnrollmentDocument(serde_json::json!({"a": 1})),
    };
    let replace = proto::ReplaceSystemDiskRequest {
        computer_id: COMPUTER_ID.to_owned(),
        image: "macro-box/2026-11-24".to_owned(),
    };

    let set_wire = super::set_enrollment_request(computer_id(), set.clone());

    assert_eq!(
        <(ComputerId, SetEnrollment)>::try_from(set_wire),
        Ok((computer_id(), set))
    );
    assert_eq!(
        <(ComputerId, ReplaceSystemDisk)>::try_from(replace),
        Ok((
            computer_id(),
            ReplaceSystemDisk {
                image: GuestImage::try_new("macro-box/2026-11-24").unwrap(),
            }
        ))
    );
}

#[test]
fn an_agents_computer_has_no_pairing_and_a_bad_pairing_is_refused() {
    let unpaired_create = CreateComputer {
        pairing_id: None,
        role: ComputerRole::Agent,
        ..create()
    };
    let unpaired_set = SetEnrollment {
        generation: EnrollmentGeneration::new(4),
        pairing_id: None,
        enrollment: EnrollmentDocument(serde_json::json!({})),
    };
    let unpaired_computer = Computer {
        pairing_id: None,
        ..computer()
    };
    let create_wire = super::create_computer_request(computer_id(), unpaired_create.clone());
    let bad_pairing = proto::CreateComputerRequest {
        pairing_id: Some("not a uuid".to_owned()),
        ..create_wire.clone()
    };

    assert_eq!(create_wire.pairing_id, None);
    assert_eq!(
        <(ComputerId, CreateComputer)>::try_from(create_wire),
        Ok((computer_id(), unpaired_create))
    );
    assert_eq!(
        <(ComputerId, SetEnrollment)>::try_from(super::set_enrollment_request(
            computer_id(),
            unpaired_set.clone()
        )),
        Ok((computer_id(), unpaired_set))
    );
    assert_eq!(
        Computer::try_from(proto::Computer::from(unpaired_computer.clone())),
        Ok(unpaired_computer)
    );
    assert!(matches!(
        <(ComputerId, CreateComputer)>::try_from(bad_pairing),
        Err(ConversionError::Invalid {
            field: "pairing_id",
            ..
        })
    ));
}

#[test]
fn an_unspecified_or_unknown_action_is_refused() {
    assert_eq!(
        action(proto::Action::Unspecified.into()),
        Err(ConversionError::Missing { field: "action" })
    );
    assert!(matches!(
        action(42),
        Err(ConversionError::Invalid {
            field: "action",
            ..
        })
    ));
}

fn digest(name: ImageFileName) -> ImageFileDigest {
    ImageFileDigest {
        name,
        sha256: Sha256Digest::try_new(DIGEST).unwrap(),
        bytes: 7,
    }
}

#[test]
fn a_staging_request_survives_the_round_trip_and_a_bad_digest_is_refused() {
    let request = StageImage {
        image: GuestImage::try_new("macro-box/2026-11-24").unwrap(),
        files: vec![ImageFileSource {
            name: ImageFileName::RootfsExt4,
            url: SourceUrl("https://images.example/rootfs.zst".to_owned()),
            sha256: Sha256Digest::try_new(DIGEST).unwrap(),
            bytes: 1 << 30,
        }],
    };
    let mut bad_digest = proto::StageImageRequest::from(request.clone());
    bad_digest.files[0].sha256 = "ABC".to_owned();

    assert_eq!(
        StageImage::try_from(proto::StageImageRequest::from(request.clone())),
        Ok(request)
    );
    assert!(matches!(
        StageImage::try_from(bad_digest),
        Err(ConversionError::Invalid {
            field: "files.sha256",
            ..
        })
    ));
}

#[test]
fn every_image_state_survives_the_round_trip() {
    let image = GuestImage::try_new("macro-box/2026-11-24").unwrap();
    let states = [
        ImageState::Ready { files: None },
        ImageState::Ready {
            files: Some(vec![
                digest(ImageFileName::Vmlinux),
                digest(ImageFileName::BootArgs),
            ]),
        },
        ImageState::Staging,
        ImageState::Failed {
            reason: "checksum".to_owned(),
        },
        ImageState::Conflict {
            files: vec![digest(ImageFileName::RootfsExt4)],
        },
    ];

    for state in states {
        let staged = StagedImage {
            image: image.clone(),
            state,
        };
        assert_eq!(
            StagedImage::try_from(proto::StagedImage::from(staged.clone())),
            Ok(staged)
        );
    }
}

#[test]
fn move_requests_survive_the_round_trip() {
    let expect = ExpectMove {
        ticket: MoveTicket::new("ticket".to_owned()),
        expires_at: time("2026-12-01T00:00:00Z"),
    };
    let replicate = Replicate {
        target: "10.88.0.3:8446".to_owned(),
        ticket: MoveTicket::new("ticket".to_owned()),
    };
    let adopt = AdoptComputer {
        control_plane_id: ControlPlaneId::try_new("dev").unwrap(),
        generation: EnrollmentGeneration::new(2),
    };

    assert_eq!(
        <(ComputerId, ExpectMove)>::try_from(super::expect_move_request(
            computer_id(),
            expect.clone()
        )),
        Ok((computer_id(), expect))
    );
    assert_eq!(
        <(ComputerId, Replicate)>::try_from(super::replicate_request(
            computer_id(),
            replicate.clone()
        )),
        Ok((computer_id(), replicate))
    );
    assert_eq!(
        <(ComputerId, AdoptComputer)>::try_from(super::adopt_request(computer_id(), adopt.clone())),
        Ok((computer_id(), adopt))
    );
}

#[test]
fn an_expectation_without_expiry_is_refused() {
    let request = proto::ExpectMoveRequest {
        computer_id: COMPUTER_ID.to_owned(),
        ticket: "ticket".to_owned(),
        expires_at: None,
    };

    assert_eq!(
        <(ComputerId, ExpectMove)>::try_from(request).map(drop),
        Err(ConversionError::Missing {
            field: "expires_at"
        })
    );
}

#[test]
fn holdings_and_every_replication_state_survive_the_round_trip() {
    let holding = MoveHolding {
        computer_id: computer_id(),
        live: false,
        staged: true,
        snapshots: vec!["move-1".to_owned(), "move-2".to_owned()],
    };
    let states = [
        ReplicationState::Idle,
        ReplicationState::Running,
        ReplicationState::Done,
        ReplicationState::Failed {
            message: "broken pipe".to_owned(),
        },
    ];

    assert_eq!(
        MoveHolding::try_from(proto::MoveHolding::from(holding.clone())),
        Ok(holding)
    );
    for state in states {
        let replication = Replication {
            state,
            released: true,
            snapshot: Some("move-2".to_owned()),
            incremental_from: Some("move-1".to_owned()),
            bytes: 1 << 20,
            started_at: Some(time("2026-11-30T10:00:00Z")),
            finished_at: None,
        };
        assert_eq!(
            Replication::try_from(proto::Replication::from(replication.clone())),
            Ok(replication)
        );
    }
    assert_eq!(
        Replication::try_from(proto::Replication::default()),
        Err(ConversionError::Missing { field: "state" })
    );
}

#[test]
fn exec_messages_survive_the_round_trip_and_the_trace_id_never_travels() {
    let request = ExecRequest {
        argv: vec!["cat".to_owned()],
        uid: 1000,
        gid: 1000,
        env: [("HOME".to_owned(), "/home/macro".to_owned())].into(),
        cwd: "/home/macro".to_owned(),
        trace_id: Some("5b8aa5a2d2c872e8321cf37308d69df2".to_owned()),
    };
    let outputs = [
        ExecOutput::Stdout(b"out".to_vec()),
        ExecOutput::Stderr(b"err".to_vec()),
        ExecOutput::Exited(137),
        ExecOutput::Failed("lost".to_owned()),
    ];

    assert_eq!(
        ExecMessage::try_from(super::exec_start(computer_id(), request.clone())),
        Ok(ExecMessage::Start {
            computer_id: computer_id(),
            request: ExecRequest {
                trace_id: None,
                ..request
            },
        })
    );
    for input in [ExecInput::Stdin(b"in".to_vec()), ExecInput::CloseStdin] {
        assert_eq!(
            ExecMessage::try_from(proto::ExecRequest::from(input.clone())),
            Ok(ExecMessage::Input(input))
        );
    }
    for output in outputs {
        assert_eq!(
            ExecOutput::try_from(proto::ExecResponse::from(output.clone())),
            Ok(output)
        );
    }
    assert_eq!(
        ExecMessage::try_from(proto::ExecRequest { frame: None }),
        Err(ConversionError::Missing { field: "frame" })
    );
    assert_eq!(
        ExecOutput::try_from(proto::ExecResponse { frame: None }),
        Err(ConversionError::Missing { field: "frame" })
    );
}

#[test]
fn stdin_larger_than_one_agent_frame_is_refused() {
    let largest = firecracker_host_api::exec::MAX_FRAME_BYTES as usize - 1;
    let fits = proto::ExecRequest::from(ExecInput::Stdin(vec![0; largest]));
    let too_large = proto::ExecRequest::from(ExecInput::Stdin(vec![0; largest + 1]));

    assert!(ExecMessage::try_from(fits).is_ok());
    assert!(matches!(
        ExecMessage::try_from(too_large),
        Err(ConversionError::Invalid {
            field: "frame.stdin",
            ..
        })
    ));
}

#[test]
fn a_start_larger_than_one_agent_frame_is_refused() {
    let request = |argument: usize| ExecRequest {
        argv: vec!["x".repeat(argument)],
        uid: 0,
        gid: 0,
        env: Default::default(),
        cwd: "/".to_owned(),
        trace_id: None,
    };
    let frame = firecracker_host_api::exec::MAX_FRAME_BYTES as usize;

    assert!(ExecMessage::try_from(super::exec_start(computer_id(), request(frame / 2))).is_ok());
    assert!(matches!(
        ExecMessage::try_from(super::exec_start(computer_id(), request(frame))),
        Err(ConversionError::Invalid {
            field: "frame.start",
            ..
        })
    ));
}
