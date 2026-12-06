use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use strum::IntoEnumIterator;
use uuid::Uuid;

use crate::command::{
    AgentCommand, AgentOutcome, AgentRefusal, Capabilities, Capability, ClipboardCommand,
    ClipboardOutcome, Environment, GuestCommand, GuestOutcome, HandBack, HomeCommand, HomeOutcome,
    RuntimeCommand, RuntimeOutcome, ScreenCommand, ScreenDrive, ScreenOutcome,
};
use crate::frame::{
    Build, Envelope, GuestEvent, GuestFrame, HarnessFrame, Hello, HomeStatus, PROTOCOL_VERSION,
    Progress,
};
use crate::runtime::{
    GuestRuntimeOutcome, GuestRuntimeOutcomeKind, RuntimeBundle, RuntimeRefusal,
    RuntimeUpdateProgress,
};

fn bundle() -> RuntimeBundle {
    RuntimeBundle {
        version: "a".repeat(40),
        digest: "b".repeat(64),
        url:
            "https://bucket.example/agent-runtime-bundles/x/runtime.tar.zst?X-Amz-Signature=secret"
                .to_owned(),
    }
}

fn environment(key: &str) -> Environment {
    Environment(BTreeMap::from([(
        key.to_owned(),
        "secret-value".to_owned(),
    )]))
}

fn drive() -> ScreenDrive {
    ScreenDrive {
        id: "0123456789abcdef01234567".to_owned(),
        driver: Some("Driver Name".to_owned()),
        taken_at_ms: 1_764_892_800_000,
    }
}

/// One command for each capability, so a new command fails here until it has one.
fn command(capability: Capability) -> GuestCommand {
    match capability {
        Capability::AgentDeliver => GuestCommand::Agent(AgentCommand::Deliver {
            environment: environment("MACRO_API_KEY"),
            browser_network: environment("MACRO_BROWSER_NETWORK_KEY"),
        }),
        Capability::AgentRemove => GuestCommand::Agent(AgentCommand::Remove {}),
        Capability::RuntimeInstall => {
            GuestCommand::Runtime(RuntimeCommand::Install { bundle: bundle() })
        }
        Capability::RuntimeUpdate => {
            GuestCommand::Runtime(RuntimeCommand::Update { bundle: bundle() })
        }
        Capability::RuntimeStatus => GuestCommand::Runtime(RuntimeCommand::Status {}),
        Capability::HomeRebuild => GuestCommand::Home(HomeCommand::Rebuild {}),
        Capability::ScreenTake => GuestCommand::Screen(ScreenCommand::Take { drive: drive() }),
        Capability::ScreenRelease => GuestCommand::Screen(ScreenCommand::Release {
            drive: drive(),
            hand_back: HandBack {
                returned_at_ms: 1_764_892_860_000,
                note: Some("hand-back note".to_owned()),
            },
        }),
        Capability::ScreenIdentify => GuestCommand::Screen(ScreenCommand::Identify {
            harness_id: Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0a01),
        }),
        Capability::ClipboardCheck => GuestCommand::Clipboard(ClipboardCommand::Check {}),
    }
}

fn round_trips<Value: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &Value) {
    let json = serde_json::to_value(value).expect("serializes");
    let back: Value = serde_json::from_value(json.clone()).expect("parses back");
    assert_eq!(&back, value, "{json}");
}

fn outcomes() -> Vec<GuestOutcome> {
    let mut outcomes = vec![
        GuestOutcome::Agent(AgentOutcome::Delivered {}),
        GuestOutcome::Agent(AgentOutcome::Removed {}),
        GuestOutcome::Agent(AgentOutcome::Failed {}),
        GuestOutcome::Runtime(RuntimeOutcome::Selected { version: None }),
        GuestOutcome::Runtime(RuntimeOutcome::Busy {}),
        GuestOutcome::Home(HomeOutcome::Rebuilt {}),
        GuestOutcome::Home(HomeOutcome::Current {}),
        GuestOutcome::Screen(ScreenOutcome::Taken {}),
        GuestOutcome::Screen(ScreenOutcome::Released {}),
        GuestOutcome::Screen(ScreenOutcome::Superseded {}),
        GuestOutcome::Screen(ScreenOutcome::Identified {}),
        GuestOutcome::Screen(ScreenOutcome::Failed {}),
        GuestOutcome::Clipboard(ClipboardOutcome::Clear {}),
        GuestOutcome::Clipboard(ClipboardOutcome::Secret {}),
        GuestOutcome::Clipboard(ClipboardOutcome::Failed {}),
        GuestOutcome::Home(HomeOutcome::Failed {}),
        GuestOutcome::Home(HomeOutcome::NoConfiguration {}),
        GuestOutcome::Home(HomeOutcome::Busy {}),
    ];
    outcomes.extend(
        AgentRefusal::iter().map(|reason| GuestOutcome::Agent(AgentOutcome::Refused { reason })),
    );
    outcomes.extend(runtime_results().into_iter().map(|result| {
        GuestOutcome::Runtime(RuntimeOutcome::Finished {
            result,
            from: Some("c".repeat(40)),
        })
    }));
    outcomes
}

/// Every runtime result, every refusal among them, so a new kind fails
/// here until it has one.
fn runtime_results() -> Vec<GuestRuntimeOutcome> {
    GuestRuntimeOutcomeKind::iter()
        .flat_map(|kind| match kind {
            GuestRuntimeOutcomeKind::Applied => vec![GuestRuntimeOutcome::Applied {}],
            GuestRuntimeOutcomeKind::Refused => RuntimeRefusal::iter()
                .map(|reason| GuestRuntimeOutcome::Refused { reason })
                .collect(),
            GuestRuntimeOutcomeKind::RolledBack => vec![GuestRuntimeOutcome::RolledBack {}],
            GuestRuntimeOutcomeKind::RollbackFailed => {
                vec![GuestRuntimeOutcome::RollbackFailed {}]
            }
            GuestRuntimeOutcomeKind::Busy => vec![GuestRuntimeOutcome::Busy {}],
            GuestRuntimeOutcomeKind::Incompatible => vec![GuestRuntimeOutcome::Incompatible {}],
        })
        .collect()
}

#[test]
fn every_command_round_trips_in_its_envelope_and_names_its_capability() {
    for capability in Capability::iter() {
        let command = command(capability);
        assert_eq!(command.capability(), capability);
        round_trips(&HarnessFrame::Command {
            envelope: Envelope {
                id: Uuid::now_v7(),
                traceparent: Some(
                    "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".to_owned(),
                ),
                deadline_ms: 900_000,
                command,
            },
        });
    }
    round_trips(&HarnessFrame::Ack { id: Uuid::now_v7() });
}

#[test]
fn every_guest_frame_round_trips() {
    let id = Uuid::now_v7();
    let mut frames = vec![
        GuestFrame::Hello {
            hello: Hello {
                protocol: PROTOCOL_VERSION,
                build: Build {
                    version: "0.1.0".to_owned(),
                    commit: "d".repeat(40),
                },
                capabilities: Capabilities {
                    known: Capability::iter().collect(),
                    unknown: vec!["browserLease".to_owned()],
                },
                image: Some("macro-box-agent-2026.12.05".to_owned()),
                generation: 3,
                runtime: Some("e".repeat(40)),
                home: HomeStatus::Active,
            },
        },
        GuestFrame::Progress {
            id,
            progress: Progress::Runtime(RuntimeUpdateProgress::Replacing {
                from: "image".to_owned(),
            }),
        },
        GuestFrame::Progress {
            id,
            progress: Progress::Runtime(RuntimeUpdateProgress::Fenced {}),
        },
        GuestFrame::Progress {
            id,
            progress: Progress::Runtime(RuntimeUpdateProgress::Restarted {}),
        },
    ];
    frames.extend(HomeStatus::iter().map(|status| GuestFrame::Event {
        event: GuestEvent::Home { status },
    }));
    frames.extend(
        outcomes()
            .into_iter()
            .map(|outcome| GuestFrame::Outcome { id, outcome }),
    );
    for frame in &frames {
        round_trips(frame);
    }
}

#[test]
fn the_json_is_flat_and_camel_case() {
    let json = serde_json::to_value(command(Capability::RuntimeUpdate)).expect("serializes");
    assert_eq!(json["area"], "runtime");
    assert_eq!(json["command"], "update");
    assert_eq!(json["bundle"]["version"], "a".repeat(40));
    let json = serde_json::to_value(command(Capability::AgentDeliver)).expect("serializes");
    assert_eq!(
        json["browserNetwork"]["MACRO_BROWSER_NETWORK_KEY"],
        "secret-value"
    );
}

#[test]
fn a_refusal_carries_its_reason_and_nothing_else() {
    let outcome = GuestOutcome::Runtime(RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::Refused {
            reason: RuntimeRefusal::NoReadinessReceipt,
        },
        from: None,
    });
    let json = serde_json::to_value(&outcome).expect("serializes");
    assert_eq!(
        json["result"],
        serde_json::json!({"outcome": "refused", "reason": "noReadinessReceipt"})
    );
    assert_eq!(
        <&str>::from(RuntimeRefusal::NoReadinessReceipt),
        "noReadinessReceipt"
    );

    for json in [
        r#"{"outcome": "refused"}"#,
        r#"{"outcome": "refused", "reason": "noReadinessReceipt", "detail": "x"}"#,
        r#"{"outcome": "refused", "reason": "the baseline has no receipt"}"#,
        r#"{"outcome": "applied", "reason": "noReadinessReceipt"}"#,
        r#""refused""#,
    ] {
        assert!(
            serde_json::from_str::<GuestRuntimeOutcome>(json).is_err(),
            "{json}"
        );
    }
}

#[test]
fn a_stray_field_is_refused_even_on_a_command_without_fields() {
    for json in [
        r#"{"area": "runtime", "command": "status", "extra": 1}"#,
        r#"{"area": "home", "command": "rebuild", "extra": 1}"#,
        r#"{"area": "agent", "command": "remove", "extra": 1}"#,
        r#"{"area": "clipboard", "command": "check", "extra": 1}"#,
    ] {
        assert!(
            serde_json::from_str::<GuestCommand>(json).is_err(),
            "{json}"
        );
    }
}

#[test]
fn debug_never_shows_a_credential_or_the_download_url() {
    let debug = format!("{:?}", command(Capability::AgentDeliver));
    assert!(debug.contains("MACRO_API_KEY"), "{debug}");
    assert!(!debug.contains("secret-value"), "{debug}");
    let debug = format!("{:?}", command(Capability::RuntimeUpdate));
    assert!(!debug.contains("X-Amz-Signature"), "{debug}");
}

#[test]
fn debug_never_shows_a_drivers_name_or_note() {
    for capability in [Capability::ScreenTake, Capability::ScreenRelease] {
        let debug = format!("{:?}", command(capability));
        assert!(debug.contains("0123456789abcdef01234567"), "{debug}");
        assert!(!debug.contains("Driver Name"), "{debug}");
        assert!(!debug.contains("hand-back note"), "{debug}");
    }
}

#[test]
fn a_screen_command_is_camel_case_and_refuses_a_stray_field() {
    let json = serde_json::to_value(command(Capability::ScreenRelease)).expect("serializes");
    assert_eq!(
        json,
        serde_json::json!({
            "area": "screen",
            "command": "release",
            "drive": {"id": "0123456789abcdef01234567", "driver": "Driver Name", "takenAtMs": 1_764_892_800_000_i64},
            "handBack": {"returnedAtMs": 1_764_892_860_000_i64, "note": "hand-back note"},
        })
    );
    let stray = r#"{"area": "screen", "command": "take", "drive": {"id": "0123456789abcdef01234567", "driver": null, "takenAtMs": 1, "name": "x"}}"#;
    assert!(serde_json::from_str::<GuestCommand>(stray).is_err());

    assert_eq!(
        serde_json::to_value(command(Capability::ScreenIdentify)).expect("serializes"),
        serde_json::json!({
            "area": "screen",
            "command": "identify",
            "harnessId": "00000000-0000-7000-8000-000000000a01",
        })
    );
    // Only an id: never a path or a line the agent's reader would take.
    let not_an_id = r#"{"area": "screen", "command": "identify", "harnessId": "../harness-id\n"}"#;
    assert!(serde_json::from_str::<GuestCommand>(not_an_id).is_err());
}

#[test]
fn a_drive_id_is_24_lowercase_hex_digits() {
    assert!(ScreenDrive::valid_id("0123456789abcdef01234567"));
    for id in [
        "",
        "0123456789abcdef0123456",
        "0123456789abcdef012345678",
        "0123456789ABCDEF01234567",
        "0123456789abcdef0123456/",
    ] {
        assert!(!ScreenDrive::valid_id(id), "{id:?}");
    }
}

#[test]
fn a_hello_with_a_capability_this_build_does_not_know_decodes_without_it() {
    let json = serde_json::json!({
        "frame": "hello",
        "hello": {
            "protocol": PROTOCOL_VERSION,
            "build": {"version": "0.1.0", "commit": "d".repeat(40)},
            "capabilities": ["agentDeliver", "browserLease", "runtimeStatus", "screenZoom"],
            "image": null,
            "generation": 3,
            "runtime": null,
            "home": "active",
        },
    });
    let GuestFrame::Hello { hello } = serde_json::from_value(json).expect("decodes") else {
        panic!("not a hello");
    };
    assert_eq!(
        hello.capabilities.known,
        [Capability::AgentDeliver, Capability::RuntimeStatus]
    );
    assert_eq!(hello.capabilities.unknown, ["browserLease", "screenZoom"]);
    assert!(hello.capabilities.contains(Capability::RuntimeStatus));
    assert!(!hello.capabilities.contains(Capability::ScreenTake));
    // A capability list that is not names still fails.
    assert!(serde_json::from_str::<Capabilities>(r#"[1]"#).is_err());
    assert!(serde_json::from_str::<Capabilities>(r#""agentDeliver""#).is_err());
}

#[test]
fn every_capability_has_its_wire_name() {
    for capability in Capability::iter() {
        let name = serde_json::to_value(capability).expect("serializes");
        assert_eq!(name, <&str>::from(capability));
        let listed: Capabilities =
            serde_json::from_value(serde_json::json!([name])).expect("decodes");
        assert_eq!(listed, Capabilities::from(vec![capability]));
    }
}

#[test]
fn only_installs_updates_and_rebuilds_are_long() {
    let long: Vec<Capability> = Capability::iter()
        .filter(|capability| command(*capability).long())
        .collect();
    assert_eq!(
        long,
        [
            Capability::RuntimeInstall,
            Capability::RuntimeUpdate,
            Capability::HomeRebuild
        ]
    );
}

#[test]
fn an_environment_is_well_formed_only_with_variable_names_and_single_line_values() {
    assert!(environment("MACRO_API_KEY").well_formed());
    assert!(environment("A1_B").well_formed());
    assert!(Environment::default().well_formed());
    for name in [
        "",
        "lower",
        "1DIGIT",
        "_UNDERSCORE",
        "WITH-DASH",
        "WITH SPACE",
    ] {
        assert!(!environment(name).well_formed(), "{name:?}");
    }
    for value in ["two\nlines", "carriage\rreturn", "nul\0byte"] {
        let environment = Environment(BTreeMap::from([("NAME".to_owned(), value.to_owned())]));
        assert!(!environment.well_formed(), "{value:?}");
    }
}
