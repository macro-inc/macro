//! `RemoteEnvironment` against the real server stack (`macro_rpc`'s
//! server and [`crate::server::router`]) over in-memory connections, backed
//! by environments the tests control: frames arrive in order, a cancel and a
//! dropped stream both reach the environment, a busy host is retried once on
//! the next channel, errors keep their meaning, oversize messages and
//! callers outside the policy never reach the environment, and a service
//! that can't be reached fails the run.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use code_execution_environment_core::testing::{RunScript, ScriptedEnvironment};
use code_execution_environment_core::{
    CheckError, CheckReport, CheckRequest, Diagnostic, ExecutionEnvironment, ExecutionFailure,
    FailureCode, Finished, Frame, Frames, LogLevel, Outcome, RunRequest, SourceFile, StartError,
};
use futures::StreamExt;
use hyper_util::rt::TokioIo;
use macro_rpc::client::traced;
use macro_rpc::server::{PeerIdentity, ServerBuilder};
use pretty_assertions::assert_eq;
use serde_json::json;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::transport::Channel;

use crate::caller::policy;
use crate::client::RemoteEnvironment;
use crate::convert::test::run_request;
use crate::generated as proto;
use crate::server::{router, settings};

const HARNESS: &str = "spiffe://macro.com/local/agent-harness-service";
const EMAIL: &str = "spiffe://macro.com/local/email-service";
/// Long enough for anything that should happen; a test that waits this
/// long has failed.
const PATIENCE: Duration = Duration::from_secs(10);

/// A channel to `environment` served as the caller `identity`, over one
/// in-memory connection.
async fn serve(environment: Arc<dyn ExecutionEnvironment>, identity: Option<&str>) -> Channel {
    let server = router(ServerBuilder::new(settings()), environment, policy())
        .build()
        .await
        .unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    let peer = identity.map(PeerIdentity::new);
    tokio::spawn(async move {
        server
            .serve_connection_from(
                server_io,
                peer,
                TaskTracker::new(),
                CancellationToken::new(),
            )
            .await;
    });
    let mut client_io = Some(client_io);
    tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap()
}

/// The harness's client of one scripted service.
async fn harness(environment: Arc<ScriptedEnvironment>) -> RemoteEnvironment {
    RemoteEnvironment::over_channels([serve(environment, Some(HARNESS)).await])
}

fn finished(outcome: Outcome) -> Frame {
    Frame::Finished(Finished {
        outcome,
        audit: None,
        usage: None,
        result_summarized_from_bytes: None,
    })
}

fn unavailable() -> Frame {
    finished(Outcome::Failed {
        error: ExecutionFailure::new(
            FailureCode::Internal,
            "code execution is unavailable; run it again shortly",
        ),
    })
}

async fn collect(frames: Frames) -> Vec<Frame> {
    tokio::time::timeout(PATIENCE, frames.collect())
        .await
        .expect("the run ended")
}

async fn run(
    environment: &RemoteEnvironment,
    request: RunRequest,
) -> Result<Vec<Frame>, StartError> {
    let frames = environment.run(request, CancellationToken::new()).await?;
    Ok(collect(frames).await)
}

#[tokio::test]
async fn frames_stream_in_order_and_the_request_arrives_whole() {
    let service = Arc::new(ScriptedEnvironment::new());
    let script = vec![
        Frame::Log {
            level: LogLevel::Info,
            message: "one".to_owned(),
        },
        Frame::Progress {
            value: json!({"step": 2}),
        },
        Frame::Log {
            level: LogLevel::Warn,
            message: "three".to_owned(),
        },
        finished(Outcome::Succeeded {
            value: json!({"ok": true}),
        }),
    ];
    service.push_run(RunScript::Frames(script.clone()));
    let remote = harness(Arc::clone(&service)).await;

    assert_eq!(run(&remote, run_request()).await.unwrap(), script);

    let received = service.run_requests();
    assert_eq!(received.len(), 1);
    let sent = run_request();
    assert_eq!(received[0].run_id, sent.run_id);
    assert_eq!(received[0].program, sent.program);
    assert_eq!(received[0].context.token, sent.context.token);
    assert_eq!(received[0].context.endpoints, sent.context.endpoints);
    assert_eq!(received[0].context.unattended, sent.context.unattended);
    assert_eq!(received[0].limits, sent.limits);
}

#[tokio::test]
async fn a_cancel_finishes_the_run_cancelled() {
    let service = Arc::new(ScriptedEnvironment::new());
    let started = Frame::Log {
        level: LogLevel::Info,
        message: "started".to_owned(),
    };
    service.push_run(RunScript::UntilCancelled(vec![started.clone()]));
    let remote = harness(Arc::clone(&service)).await;

    let cancel = CancellationToken::new();
    let mut frames = remote.run(run_request(), cancel.clone()).await.unwrap();
    assert_eq!(frames.next().await, Some(started));
    cancel.cancel();
    assert_eq!(collect(frames).await, vec![finished(Outcome::Cancelled)]);
}

/// An environment whose one run never ends by itself, and which reports
/// when its run's token is cancelled and its frames are dropped.
struct Watched {
    cancelled: Mutex<Option<CancellationToken>>,
    dropped: Mutex<Option<oneshot::Sender<()>>>,
}

/// Tells its receiver when it is dropped.
struct OnDrop(Option<oneshot::Sender<()>>);

impl Drop for OnDrop {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

#[async_trait]
impl ExecutionEnvironment for Watched {
    async fn run(&self, _: RunRequest, cancel: CancellationToken) -> Result<Frames, StartError> {
        *self.cancelled.lock().unwrap() = Some(cancel);
        let guard = OnDrop(self.dropped.lock().unwrap().take());
        let started = Frame::Log {
            level: LogLevel::Info,
            message: "started".to_owned(),
        };
        let forever = futures::stream::pending().map(move |frame: Frame| {
            let _ = &guard;
            frame
        });
        Ok(futures::stream::once(std::future::ready(started))
            .chain(forever)
            .boxed())
    }

    async fn check(&self, _: CheckRequest) -> Result<CheckReport, CheckError> {
        Err(CheckError::Internal)
    }
}

#[tokio::test]
async fn dropping_the_frames_cancels_and_drops_the_run_on_the_service() {
    let (dropped_tx, dropped) = oneshot::channel();
    let service = Arc::new(Watched {
        cancelled: Mutex::new(None),
        dropped: Mutex::new(Some(dropped_tx)),
    });
    let remote = RemoteEnvironment::over_channels([serve(service.clone(), Some(HARNESS)).await]);

    let mut frames = remote
        .run(run_request(), CancellationToken::new())
        .await
        .unwrap();
    assert!(matches!(frames.next().await, Some(Frame::Log { .. })));
    let token = service.cancelled.lock().unwrap().clone().unwrap();
    assert!(!token.is_cancelled());

    drop(frames);
    tokio::time::timeout(PATIENCE, dropped)
        .await
        .expect("the service dropped the run's frames")
        .unwrap();
    tokio::time::timeout(PATIENCE, token.cancelled())
        .await
        .expect("the service cancelled the run");
}

#[tokio::test]
async fn a_busy_host_is_tried_once_more_on_the_next_channel() {
    let busy = Arc::new(ScriptedEnvironment::new());
    busy.push_run(RunScript::Refuse(StartError::Busy));
    let free = Arc::new(ScriptedEnvironment::new());
    free.push_run(RunScript::succeeds(json!(7)));
    let remote = RemoteEnvironment::over_channels([
        serve(busy.clone(), Some(HARNESS)).await,
        serve(free.clone(), Some(HARNESS)).await,
    ]);

    assert_eq!(
        run(&remote, run_request()).await.unwrap(),
        vec![finished(Outcome::Succeeded { value: json!(7) })]
    );
    assert_eq!(busy.run_requests().len(), 1);
    assert_eq!(free.run_requests().len(), 1);

    // Busy twice: the caller hears busy, after exactly two tries.
    busy.push_run(RunScript::Refuse(StartError::Busy));
    free.push_run(RunScript::Refuse(StartError::Busy));
    assert_eq!(
        run(&remote, run_request()).await.unwrap_err(),
        StartError::Busy
    );
    assert_eq!(busy.run_requests().len() + free.run_requests().len(), 4);
}

#[tokio::test]
async fn start_errors_keep_their_meaning() {
    let service = Arc::new(ScriptedEnvironment::new());
    service.push_run(RunScript::Refuse(StartError::Unavailable));
    service.push_run(RunScript::Refuse(StartError::InvalidRequest("endpoints")));
    let remote = harness(service.clone()).await;

    assert_eq!(
        run(&remote, run_request()).await.unwrap_err(),
        StartError::Unavailable
    );
    assert!(matches!(
        run(&remote, run_request()).await.unwrap_err(),
        StartError::InvalidRequest(_)
    ));

    // A request the service can't convert never reaches the environment.
    let mut empty = run_request();
    empty.program.source.clear();
    assert!(matches!(
        run(&remote, empty).await.unwrap_err(),
        StartError::InvalidRequest(_)
    ));
    assert_eq!(service.run_requests().len(), 2);
}

#[tokio::test]
async fn a_run_that_breaks_its_contract_fails_as_unavailable() {
    let service = Arc::new(ScriptedEnvironment::new());
    let log = Frame::Log {
        level: LogLevel::Info,
        message: "then nothing".to_owned(),
    };
    service.push_run(RunScript::Frames(vec![log.clone()]));
    let remote = harness(service).await;

    assert_eq!(
        run(&remote, run_request()).await.unwrap(),
        vec![log, unavailable()]
    );
}

#[tokio::test]
async fn a_run_past_its_deadline_times_out() {
    let service = Arc::new(ScriptedEnvironment::new());
    service.push_run(RunScript::UntilCancelled(Vec::new()));
    let remote = harness(service).await;

    let mut request = run_request();
    request.limits.deadline = Duration::from_millis(1);
    let frames = remote.run(request, CancellationToken::new()).await.unwrap();
    // The stream is bounded at the run's deadline plus the grace.
    assert_eq!(collect(frames).await, vec![finished(Outcome::TimedOut)]);
}

#[tokio::test]
async fn a_service_that_cannot_be_reached_fails_the_run_and_the_check() {
    let nowhere = tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector_lazy(tower::service_fn(|_| async {
            Err::<TokioIo<tokio::io::DuplexStream>, _>(std::io::Error::other("refused"))
        }));
    let remote = RemoteEnvironment::over_channels([nowhere]);
    assert_eq!(
        run(&remote, run_request()).await.unwrap_err(),
        StartError::Unavailable
    );
    assert_eq!(
        remote.check(check_request()).await.unwrap_err(),
        CheckError::Unavailable
    );

    let none = RemoteEnvironment::over_channels([]);
    assert_eq!(
        run(&none, run_request()).await.unwrap_err(),
        StartError::Unavailable
    );
    assert_eq!(
        none.check(check_request()).await.unwrap_err(),
        CheckError::Unavailable
    );
}

#[tokio::test]
async fn a_caller_outside_the_policy_never_reaches_the_environment() {
    let service = Arc::new(ScriptedEnvironment::new());
    service.push_run(RunScript::succeeds(json!(1)));
    for identity in [Some(EMAIL), None] {
        let remote = RemoteEnvironment::over_channels([serve(service.clone(), identity).await]);
        assert_eq!(
            run(&remote, run_request()).await.unwrap_err(),
            StartError::Unavailable
        );
        assert_eq!(
            remote.check(check_request()).await.unwrap_err(),
            CheckError::Unavailable
        );
    }
    assert!(service.run_requests().is_empty());
    assert!(service.check_requests().is_empty());
}

#[tokio::test]
async fn an_oversize_message_is_refused() {
    let service = Arc::new(ScriptedEnvironment::new());
    let channel = serve(service.clone(), Some(HARNESS)).await;
    let mut oversize = run_request();
    oversize.program.source = "x".repeat(crate::MAX_MESSAGE_BYTES + 1);

    // The client won't send it.
    let remote = RemoteEnvironment::over_channels([channel.clone()]);
    assert!(run(&remote, oversize.clone()).await.is_err());

    // And the service won't read it from a client that would.
    let lax = crate::generated::CodeExecutionServiceRpcClient::new(
        traced(channel),
        4 * crate::MAX_MESSAGE_BYTES,
    );
    let start = proto::RunInput {
        input: Some(proto::run_input::Input::Start(oversize.into())),
    };
    let answer = lax
        .run::<crate::CodeExecutionErrors, _>(
            PATIENCE,
            None,
            futures::stream::once(std::future::ready(start)).chain(futures::stream::pending()),
        )
        .await;
    let refused = match answer {
        Err(error) => Some(error),
        Ok(mut frames) => frames.next().await.and_then(Result::err),
    };
    assert!(refused.is_some(), "the service read an oversize message");
    assert!(service.run_requests().is_empty());
}

fn check_request() -> CheckRequest {
    CheckRequest {
        files: vec![SourceFile {
            name: "main.ts".to_owned(),
            source: "export async function main() {}".to_owned(),
        }],
        declarations: "declare global {}".to_owned(),
        imports: ["@macro-inc/sdk".to_owned()].into(),
    }
}

#[tokio::test]
async fn a_check_answers_over_the_wire_what_the_environment_answers() {
    let service = Arc::new(ScriptedEnvironment::new());
    let report = CheckReport {
        diagnostics: vec![Diagnostic {
            file: Some("main.ts".to_owned()),
            message: "TS2304 main.ts:1:1".to_owned(),
        }],
        fingerprint: "sdk-1".to_owned(),
    };
    service.push_check(Ok(report.clone()));
    service.push_check(Err(CheckError::InvalidSource));
    service.push_check(Err(CheckError::Internal));
    service.push_check(Err(CheckError::Unavailable));
    let remote = harness(service.clone()).await;

    assert_eq!(remote.check(check_request()).await.unwrap(), report);
    assert_eq!(service.check_requests(), vec![check_request()]);
    for expected in [
        CheckError::InvalidSource,
        CheckError::Internal,
        CheckError::Unavailable,
    ] {
        assert_eq!(remote.check(check_request()).await.unwrap_err(), expected);
    }
}

#[tokio::test]
async fn a_busy_check_is_tried_once_more_on_the_next_channel() {
    let busy = Arc::new(ScriptedEnvironment::new());
    busy.push_check(Err(CheckError::Busy));
    busy.push_check(Err(CheckError::Busy));
    let free = Arc::new(ScriptedEnvironment::new());
    free.push_check(Err(CheckError::Busy));
    let remote = RemoteEnvironment::over_channels([
        serve(busy.clone(), Some(HARNESS)).await,
        serve(free.clone(), Some(HARNESS)).await,
    ]);

    // busy, then free (busy too): the caller hears busy.
    assert_eq!(
        remote.check(check_request()).await.unwrap_err(),
        CheckError::Busy
    );
    // busy, then free (unscripted: passes).
    assert_eq!(
        remote.check(check_request()).await.unwrap().diagnostics,
        Vec::new()
    );
    assert_eq!(busy.check_requests().len(), 2);
    assert_eq!(free.check_requests().len(), 2);
}
