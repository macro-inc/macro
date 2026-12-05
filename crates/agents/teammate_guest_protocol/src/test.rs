use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use strum::IntoEnumIterator;
use uuid::Uuid;

use crate::command::{
    AgentCommand, AgentOutcome, AgentRefusal, Capability, Environment, GuestCommand, GuestOutcome,
    HomeCommand, HomeOutcome, RuntimeCommand, RuntimeOutcome,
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
                capabilities: Capability::iter().collect(),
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
