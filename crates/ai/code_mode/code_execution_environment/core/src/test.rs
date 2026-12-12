use super::testing::{RunScript, SCRIPTED_FINGERPRINT, ScriptedEnvironment};
use super::*;
use futures::StreamExt;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const TOKEN: &str = "eyJhbGciOiJIUzI1NiJ9.secret-run-token.sig";

fn request() -> RunRequest {
    RunRequest {
        run_id: Uuid::now_v7(),
        program: Program {
            source: "export async function main() { return 1 }".to_owned(),
            module: None,
            approved_methods: None,
        },
        context: RunContext {
            token: RunToken::new(TOKEN),
            session_id: Some(Uuid::now_v7()),
            execution_id: None,
            endpoints: Endpoints {
                hosts: BTreeMap::from([("api".to_owned(), "https://api.example".to_owned())]),
                web_app_url: "https://app.example".to_owned(),
            },
            unattended: None,
        },
        limits: RunLimits {
            deadline: Duration::from_secs(30),
            max_frame_bytes: 256 * 1024,
            max_output_bytes: 2 * 1024 * 1024,
            max_result_bytes: 64 * 1024,
            max_calls_per_operation: 200,
            max_cpu: None,
            priority: Priority::Attended,
            module: ModuleLimits {
                max_value_bytes: 1024 * 1024,
                max_calls: 1000,
                max_requests: 200,
                max_response_bytes: 16 * 1024 * 1024,
                max_total_response_bytes: 64 * 1024 * 1024,
                request_timeout: Duration::from_secs(30),
            },
        },
    }
}

fn finished(outcome: Outcome) -> Finished {
    Finished {
        outcome,
        audit: None,
        usage: None,
        result_summarized_from_bytes: None,
    }
}

#[test]
fn run_context_debug_never_prints_the_token() {
    let request = request();
    for text in [
        format!("{:?}", request.context.token),
        format!("{:?}", request.context),
        format!("{request:?}"),
        format!("{request:#?}"),
    ] {
        assert!(!text.contains(TOKEN), "{text}");
        assert!(!text.contains("secret-run-token"), "{text}");
    }
    assert_eq!(request.context.token.expose(), TOKEN);
}

#[test]
fn frames_round_trip_through_json() {
    let frames = [
        Frame::Log {
            level: LogLevel::Warn,
            message: "hello".to_owned(),
        },
        Frame::Progress {
            value: json!({"done": 3}),
        },
        Frame::Finished(Finished {
            outcome: Outcome::Succeeded {
                value: json!({"ok": [1, 2]}),
            },
            audit: Some(MethodAudit {
                called: BTreeSet::from(["tasks.create".to_owned()]),
                unapproved: BTreeSet::new(),
                unwatched: BTreeSet::new(),
                truncated: false,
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
            result_summarized_from_bytes: Some(100_000),
        }),
        Frame::Finished(finished(
            ExecutionFailure::new(FailureCode::Limit, "out of memory").into(),
        )),
        Frame::Finished(finished(Outcome::Cancelled)),
        Frame::Finished(finished(Outcome::TimedOut)),
    ];
    for frame in frames {
        let text = serde_json::to_string(&frame).expect("serializes");
        let back: Frame = serde_json::from_str(&text).expect("deserializes");
        assert_eq!(back, frame, "{text}");
    }
}

#[test]
fn outcome_keeps_its_wire_shape() {
    // Journals and tool results already store outcomes in this shape.
    let failed: Outcome = ExecutionFailure::new(FailureCode::Runtime, "boom").into();
    assert_eq!(
        serde_json::to_value(&failed).expect("serializes"),
        json!({"status": "failed", "error": {"code": "runtime", "message": "boom"}})
    );
    assert_eq!(
        serde_json::to_value(Outcome::TimedOut).expect("serializes"),
        json!({"status": "timed_out"})
    );
}

#[tokio::test]
async fn scripted_environment_plays_frames_and_records_requests() {
    let environment = ScriptedEnvironment::new();
    environment.push_run(RunScript::succeeds(json!(1)));
    let frames: Vec<Frame> = environment
        .run(request(), CancellationToken::new())
        .await
        .expect("starts")
        .collect()
        .await;
    assert_eq!(
        frames,
        [Frame::Finished(finished(Outcome::Succeeded {
            value: json!(1)
        }))]
    );
    assert_eq!(environment.run_requests().len(), 1);
    // Nothing scripted: refused, still recorded.
    let refused = environment.run(request(), CancellationToken::new()).await;
    assert_eq!(refused.err(), Some(StartError::Unavailable));
    assert_eq!(environment.run_requests().len(), 2);
}

#[tokio::test]
async fn scripted_environment_finishes_cancelled_on_cancel() {
    let environment = ScriptedEnvironment::new();
    let log = Frame::Log {
        level: LogLevel::Info,
        message: "started".to_owned(),
    };
    environment.push_run(RunScript::UntilCancelled(vec![log.clone()]));
    let cancel = CancellationToken::new();
    let mut frames = environment
        .run(request(), cancel.clone())
        .await
        .expect("starts");
    assert_eq!(frames.next().await, Some(log));
    cancel.cancel();
    assert_eq!(
        frames.next().await,
        Some(Frame::Finished(finished(Outcome::Cancelled)))
    );
    assert_eq!(frames.next().await, None);
}

#[tokio::test]
async fn scripted_environment_answers_checks() {
    let environment = ScriptedEnvironment::new();
    environment.push_check(Err(CheckError::Busy));
    let request = CheckRequest {
        files: vec![SourceFile {
            name: "main.ts".to_owned(),
            source: "export {}".to_owned(),
        }],
        declarations: String::new(),
        imports: BTreeSet::from(["@macro-inc/sdk".to_owned()]),
    };
    assert_eq!(
        environment.check(request.clone()).await,
        Err(CheckError::Busy)
    );
    let report = environment.check(request.clone()).await.expect("passes");
    assert!(report.diagnostics.is_empty());
    assert_eq!(report.fingerprint, SCRIPTED_FINGERPRINT);
    assert_eq!(environment.check_requests(), [request.clone(), request]);
}
