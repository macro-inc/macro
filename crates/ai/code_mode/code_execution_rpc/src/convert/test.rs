//! Every message survives a round trip through the wire types, and each
//! refuses what its contract doesn't allow, naming the field.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use code_execution_environment_core::{
    CheckReport, CheckRequest, Diagnostic, Endpoints, ExecutionFailure, FailureCode, Finished,
    Frame, LogLevel, MethodAudit, ModuleLimits, Outcome, Priority, ProcessUsage, Program,
    RunContext, RunLimits, RunRequest, RunToken, SourceFile, Unattended,
};
use macro_rpc::convert::ConversionError;
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::generated as proto;

const RUN: &str = "0195f1a2-0000-7000-8000-000000000001";
const SESSION: &str = "0195f1a2-0000-7000-8000-000000000002";
const EXECUTION: &str = "0195f1a2-0000-7000-8000-000000000003";

pub(crate) fn run_request() -> RunRequest {
    RunRequest {
        run_id: RUN.parse().unwrap(),
        program: Program {
            source: "export async function main() { return 1; }".to_owned(),
            module: Some("export function f() {}".to_owned()),
            approved_methods: Some(BTreeSet::from(["documents.get".to_owned()])),
        },
        context: RunContext {
            token: RunToken::new("token-1"),
            session_id: Some(SESSION.parse().unwrap()),
            execution_id: Some(EXECUTION.parse().unwrap()),
            endpoints: Endpoints {
                hosts: BTreeMap::from([(
                    "documents".to_owned(),
                    "https://documents.example".to_owned(),
                )]),
                web_app_url: "https://app.example".to_owned(),
            },
            unattended: Some(Unattended {
                arguments: json!({"day": "monday", "n": 2})
                    .as_object()
                    .unwrap()
                    .clone(),
                dry_run: true,
            }),
        },
        limits: RunLimits {
            deadline: Duration::from_millis(30_000),
            max_frame_bytes: 64 * 1024,
            max_output_bytes: 1024 * 1024,
            max_result_bytes: 256 * 1024,
            max_calls_per_operation: 100,
            max_cpu: Some(Duration::from_secs(10)),
            priority: Priority::Background,
            module: ModuleLimits {
                max_value_bytes: 1024,
                max_calls: 10,
                max_requests: 20,
                max_response_bytes: 4096,
                max_total_response_bytes: 8192,
                request_timeout: Duration::from_millis(5_000),
            },
        },
    }
}

/// The request as the domain compares it (`RunRequest` isn't `PartialEq`:
/// its token is compared exposed).
fn comparable(request: &RunRequest) -> String {
    format!(
        "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        request.run_id,
        request.program,
        request.context.token.expose(),
        request.context.session_id,
        request.context.execution_id,
        request.context.endpoints,
        request.context.unattended,
        request.limits,
    )
}

fn start() -> proto::Start {
    run_request().into()
}

fn refused(start: proto::Start) -> ConversionError {
    RunRequest::try_from(start).unwrap_err()
}

#[test]
fn a_run_request_round_trips() {
    let request = run_request();
    let back = RunRequest::try_from(proto::Start::from(request.clone())).unwrap();
    assert_eq!(comparable(&back), comparable(&request));

    let mut minimal = run_request();
    minimal.program.module = None;
    minimal.program.approved_methods = None;
    minimal.context.session_id = None;
    minimal.context.execution_id = None;
    minimal.context.unattended = None;
    minimal.limits.max_cpu = None;
    minimal.limits.priority = Priority::Attended;
    let back = RunRequest::try_from(proto::Start::from(minimal.clone())).unwrap();
    assert_eq!(comparable(&back), comparable(&minimal));

    // An empty approved set stays a gated run that approves nothing.
    let mut nothing_approved = run_request();
    nothing_approved.program.approved_methods = Some(BTreeSet::new());
    let back = RunRequest::try_from(proto::Start::from(nothing_approved)).unwrap();
    assert_eq!(back.program.approved_methods, Some(BTreeSet::new()));
}

#[test]
fn a_start_refuses_what_its_contract_does_not_allow() {
    let mut start_ = start();
    start_.run_id = "run-1".to_owned();
    assert_eq!(
        refused(start_),
        ConversionError::Invalid {
            field: "run_id",
            reason: "not a UUID".to_owned()
        }
    );

    for (field, strip) in [
        (
            "program",
            (|start: &mut proto::Start| start.program = None) as fn(&mut _),
        ),
        ("context", |start| start.context = None),
        ("limits", |start| start.limits = None),
        ("source", |start| {
            start.program.as_mut().unwrap().source.clear()
        }),
        ("token", |start| {
            start.context.as_mut().unwrap().token.clear()
        }),
        ("deadline_ms", |start| {
            start.limits.as_mut().unwrap().deadline_ms = 0
        }),
        ("module", |start| {
            start.limits.as_mut().unwrap().module = None
        }),
        ("priority", |start| {
            start.limits.as_mut().unwrap().priority = proto::Priority::Unspecified.into();
        }),
    ] {
        let mut start = start();
        strip(&mut start);
        assert_eq!(
            refused(start),
            ConversionError::Missing { field },
            "{field}"
        );
    }

    let mut start_ = start();
    start_.context.as_mut().unwrap().session_id = Some("nope".to_owned());
    assert!(matches!(
        refused(start_),
        ConversionError::Invalid {
            field: "session_id",
            ..
        }
    ));

    let mut start_ = start();
    start_.limits.as_mut().unwrap().priority = 99;
    assert!(matches!(
        refused(start_),
        ConversionError::Invalid {
            field: "priority",
            ..
        }
    ));

    let mut start_ = start();
    start_
        .context
        .as_mut()
        .unwrap()
        .unattended
        .as_mut()
        .unwrap()
        .arguments_json = "[1]".to_owned();
    assert_eq!(
        refused(start_),
        ConversionError::Invalid {
            field: "arguments_json",
            reason: "not a JSON object".to_owned()
        }
    );
}

fn finished(outcome: Outcome) -> Frame {
    Frame::Finished(Finished {
        outcome,
        audit: Some(MethodAudit {
            called: BTreeSet::from(["documents.get".to_owned()]),
            unapproved: BTreeSet::from(["documents.delete".to_owned()]),
            unwatched: BTreeSet::new(),
            truncated: true,
        }),
        usage: Some(ProcessUsage {
            exit_code: Some(0),
            signal: None,
            wall_ms: 120,
            cpu_ms: Some(80),
            peak_memory_bytes: Some(64 << 20),
            killed: false,
            warm: Some(true),
        }),
        result_summarized_from_bytes: Some(300_000),
    })
}

#[test]
fn every_frame_round_trips() {
    let frames = [
        Frame::Log {
            level: LogLevel::Debug,
            message: "d".to_owned(),
        },
        Frame::Log {
            level: LogLevel::Info,
            message: "i".to_owned(),
        },
        Frame::Log {
            level: LogLevel::Warn,
            message: "w".to_owned(),
        },
        Frame::Log {
            level: LogLevel::Error,
            message: "e".to_owned(),
        },
        Frame::Progress {
            value: json!({"done": 3, "of": [1, 2]}),
        },
        finished(Outcome::Succeeded {
            value: json!({"id": "x", "n": null}),
        }),
        finished(Outcome::Succeeded {
            value: serde_json::Value::Null,
        }),
        finished(Outcome::Cancelled),
        finished(Outcome::TimedOut),
        Frame::Finished(Finished {
            outcome: Outcome::Cancelled,
            audit: None,
            usage: None,
            result_summarized_from_bytes: None,
        }),
    ];
    let failures = [
        FailureCode::Compile,
        FailureCode::Runtime,
        FailureCode::Protocol,
        FailureCode::Limit,
        FailureCode::Internal,
    ]
    .map(|code| {
        finished(Outcome::Failed {
            error: ExecutionFailure::new(code, "it broke"),
        })
    });
    let out_of_memory = finished(Outcome::Failed {
        error: ExecutionFailure::exceeded(
            code_execution_environment_core::ExceededLimit::Memory { heap_mib: 128 },
            "the program ran out of memory",
        ),
    });
    for frame in frames.into_iter().chain(failures).chain([out_of_memory]) {
        let back = Frame::try_from(proto::RunFrame::from(frame.clone())).unwrap();
        assert_eq!(back, frame);
    }
}

#[test]
fn a_frame_refuses_what_its_contract_does_not_allow() {
    assert_eq!(
        Frame::try_from(proto::RunFrame { frame: None }).unwrap_err(),
        ConversionError::Missing { field: "frame" }
    );
    let log = |level| proto::RunFrame {
        frame: Some(proto::run_frame::Frame::Log(proto::Log {
            level,
            message: String::new(),
        })),
    };
    assert_eq!(
        Frame::try_from(log(proto::LogLevel::Unspecified.into())).unwrap_err(),
        ConversionError::Missing { field: "level" }
    );
    let progress = proto::RunFrame {
        frame: Some(proto::run_frame::Frame::Progress(proto::Progress {
            value_json: "{".to_owned(),
        })),
    };
    assert_eq!(
        Frame::try_from(progress).unwrap_err(),
        ConversionError::Invalid {
            field: "value_json",
            reason: "not JSON".to_owned()
        }
    );
    let finished = |finished| proto::RunFrame {
        frame: Some(proto::run_frame::Frame::Finished(finished)),
    };
    assert_eq!(
        Frame::try_from(finished(proto::Finished::default())).unwrap_err(),
        ConversionError::Missing { field: "outcome" }
    );
    let unspecified_failure = proto::Finished {
        outcome: Some(proto::finished::Outcome::Failed(proto::Failure {
            code: proto::FailureCode::Unspecified.into(),
            message: String::new(),
            exceeded: None,
        })),
        ..proto::Finished::default()
    };
    assert_eq!(
        Frame::try_from(finished(unspecified_failure)).unwrap_err(),
        ConversionError::Missing { field: "code" }
    );
}

fn check_request() -> CheckRequest {
    CheckRequest {
        files: vec![
            SourceFile {
                name: "main.ts".to_owned(),
                source: "export async function main() {}".to_owned(),
            },
            SourceFile {
                name: "helpers.ts".to_owned(),
                source: "export const x = 1;".to_owned(),
            },
        ],
        declarations: "declare global {}".to_owned(),
        imports: BTreeSet::from(["@macro-inc/sdk".to_owned(), "handlebars".to_owned()]),
    }
}

#[test]
fn a_check_round_trips() {
    let request = check_request();
    assert_eq!(
        CheckRequest::try_from(proto::CheckRequest::from(request.clone())).unwrap(),
        request
    );
    let report = CheckReport {
        diagnostics: vec![
            Diagnostic {
                file: Some("main.ts".to_owned()),
                message: "TS2345 main.ts:1:2".to_owned(),
            },
            Diagnostic {
                file: None,
                message: "elsewhere".to_owned(),
            },
        ],
        fingerprint: "sdk-abc".to_owned(),
    };
    assert_eq!(
        CheckReport::try_from(proto::CheckResponse::from(report.clone())).unwrap(),
        report
    );
}

#[test]
fn a_check_refuses_what_its_contract_does_not_allow() {
    let mut empty = proto::CheckRequest::from(check_request());
    empty.files.clear();
    assert_eq!(
        CheckRequest::try_from(empty).unwrap_err(),
        ConversionError::Missing { field: "files" }
    );
    let mut nameless = proto::CheckRequest::from(check_request());
    nameless.files[0].name.clear();
    assert_eq!(
        CheckRequest::try_from(nameless).unwrap_err(),
        ConversionError::Missing { field: "name" }
    );
    assert_eq!(
        CheckReport::try_from(proto::CheckResponse::default()).unwrap_err(),
        ConversionError::Missing {
            field: "fingerprint"
        }
    );
}

#[test]
fn the_token_crosses_only_in_its_own_field() {
    let start = start();
    let context = start.context.unwrap();
    assert_eq!(context.token, "token-1");
    // Nothing else in the request carries it.
    let rest = format!("{:?} {:?}", start.program, start.limits);
    assert!(!rest.contains("token-1"));
    // And the domain request never prints it.
    assert!(!format!("{:?}", run_request()).contains("token-1"));
}
