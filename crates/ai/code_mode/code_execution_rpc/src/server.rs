//! The server side: [`router`] serves any [`ExecutionEnvironment`] on a
//! `macro_rpc` server.
//!
//! Only a certificate of the internal CA gets a connection; the generated
//! `AuthorizedCodeExecutionService` enforces the caller policy before any
//! handler runs and answers a bare `PERMISSION_DENIED` otherwise.
//!
//! A run is one bidirectional stream. The first input is `Start`; the run's
//! cancellation token is cancelled by a later `Cancel`, by the caller's side
//! of the stream failing (it went away), and by the answer being dropped
//! (tonic drops it when the caller resets the stream or disconnects). The
//! environment's frames are dropped then too, which kills and reaps the run.
//! The answer is bounded by the caller's deadline and by the run's own
//! deadline plus [`RUN_DEADLINE_GRACE`], whichever is sooner.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use code_execution_environment_core::{
    ExecutionEnvironment, Finished, Frame, Frames, Outcome, RunRequest,
};
use futures::{Stream, StreamExt};
use macro_rpc::convert::ConversionError;
use macro_rpc::deadline::{bounded, caller_deadline};
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::{CallerPolicy, ServerBuilder, ServerSettings};
use tokio::time::Instant;
use tokio_util::sync::{CancellationToken, DropGuard};
use tokio_util::task::AbortOnDropHandle;
use tonic::{Request, Response, Status, Streaming};
use tracing::field::Empty;
use tracing::{Instrument, Span};

use crate::MAX_MESSAGE_BYTES;
use crate::caller::Rpc;
use crate::errors::{CodeExecutionErrors, ErrorCode, check_status, start_status};
use crate::generated as proto;
use crate::generated::AuthorizedCodeExecutionService;

/// How long past a run's own deadline its stream may stay open: the
/// environment's kill, reap and `Finished` happen inside it.
pub const RUN_DEADLINE_GRACE: Duration = Duration::from_secs(5);

/// How long a connection lives before its client is asked to reconnect, so
/// a harness's connections re-spread over hosts behind the load balancer.
const MAX_CONNECTION_AGE: Duration = Duration::from_secs(300);
/// How long an aged connection's calls may run on: a 30 s run plus a check.
const MAX_CONNECTION_AGE_GRACE: Duration = Duration::from_secs(60);

/// The server settings the code execution service runs with: `macro_rpc`'s
/// defaults, connections aged out after five minutes with a grace that
/// covers a run in flight.
pub fn settings() -> ServerSettings {
    ServerSettings {
        max_connection_age: Some(MAX_CONNECTION_AGE),
        max_connection_age_grace: MAX_CONNECTION_AGE_GRACE,
        ..ServerSettings::default()
    }
}

/// Serve `environment` on `server` under `policy` (the service passes
/// [`crate::caller::policy`]), with the proto's descriptors for reflection.
pub fn router<Policy>(
    server: ServerBuilder,
    environment: Arc<dyn ExecutionEnvironment>,
    policy: Policy,
) -> ServerBuilder
where
    Policy: CallerPolicy<Rpc>,
{
    server
        .add_service(
            AuthorizedCodeExecutionService::new(Adapter { environment }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .descriptor_set(proto::FILE_DESCRIPTOR_SET)
}

fn malformed(error: &ConversionError) -> Status {
    invalid_argument::<CodeExecutionErrors>(error)
}

/// The generated server's adapter to [`ExecutionEnvironment`].
struct Adapter {
    environment: Arc<dyn ExecutionEnvironment>,
}

type RunFrames = Pin<Box<dyn Stream<Item = Result<proto::RunFrame, Status>> + Send + 'static>>;

/// A span for one RPC's work: a child of the call's `rpc.server` span,
/// which adopted the caller's `traceparent`. Called outside a server (no
/// current span), it adopts the caller's trace context from the request's
/// metadata itself, before anything enters it.
fn service_span<Message>(request: &Request<Message>, span: Span) -> Span {
    if Span::current().is_none() {
        let headers = request.metadata().clone().into_headers();
        macro_tower_layers::adopt_remote_parent(&span, &headers);
    }
    span
}

#[tonic::async_trait]
impl proto::code_execution_service_server::CodeExecutionService for Adapter {
    type RunStream = RunFrames;

    async fn run(
        &self,
        request: Request<Streaming<proto::RunInput>>,
    ) -> Result<Response<RunFrames>, Status> {
        let span = service_span(
            &request,
            tracing::info_span!(
                "code_execution.service.run",
                run_id = Empty,
                outcome = Empty,
                frames = Empty,
            ),
        );
        let caller_deadline = caller_deadline(&request);
        let mut inputs = request.into_inner();

        let start = match inputs.message().instrument(span.clone()).await? {
            Some(proto::RunInput {
                input: Some(proto::run_input::Input::Start(start)),
            }) => start,
            Some(_) | None => {
                return Err(error_status::<CodeExecutionErrors>(
                    ErrorCode::InvalidRequest,
                    "the first input of a run must be start",
                ));
            }
        };
        let run = RunRequest::try_from(start).map_err(|error| malformed(&error))?;
        span.record("run_id", tracing::field::display(run.run_id));
        let deadline = Instant::now() + run.limits.deadline + RUN_DEADLINE_GRACE;
        let deadline = caller_deadline.map_or(deadline, |caller| caller.min(deadline));

        let cancel = CancellationToken::new();
        let frames = self
            .environment
            .run(run, cancel.clone())
            .instrument(span.clone())
            .await
            .map_err(|error| {
                tracing::debug!(parent: &span, error = %error, "run refused");
                start_status(&error)
            })?;

        let watcher = AbortOnDropHandle::new(tokio::spawn(
            watch_inputs(inputs, cancel.clone()).instrument(span.clone()),
        ));
        let served = ServedRun {
            frames,
            span,
            frames_sent: 0,
            finished: false,
            _cancel_on_drop: cancel.drop_guard(),
            _watcher: watcher,
        };
        let answer = bounded(served, Some(deadline), || {
            Status::deadline_exceeded("the run's deadline passed")
        });
        Ok(Response::new(Box::pin(answer)))
    }

    async fn check(
        &self,
        request: Request<proto::CheckRequest>,
    ) -> Result<Response<proto::CheckResponse>, Status> {
        let span = service_span(
            &request,
            tracing::info_span!(
                "code_execution.service.check",
                files = Empty,
                diagnostics = Empty,
            ),
        );
        let check = request
            .into_inner()
            .try_into()
            .map_err(|error| malformed(&error))?;
        let code_execution_environment_core::CheckRequest { files, .. } = &check;
        span.record("files", files.len());
        let report = self
            .environment
            .check(check)
            .instrument(span.clone())
            .await
            .map_err(|error| {
                tracing::debug!(parent: &span, error = %error, "check failed");
                check_status(error)
            })?;
        span.record("diagnostics", report.diagnostics.len());
        Ok(Response::new(report.into()))
    }
}

/// Reads the caller's inputs after `Start`: a `Cancel` cancels the run, and
/// so does the caller's side failing (it went away). The caller closing its
/// side cleanly changes nothing.
async fn watch_inputs(mut inputs: Streaming<proto::RunInput>, cancel: CancellationToken) {
    loop {
        match inputs.message().await {
            Ok(Some(proto::RunInput {
                input: Some(proto::run_input::Input::Cancel(proto::Cancel {})),
            })) => {
                tracing::debug!("run cancelled by its caller");
                cancel.cancel();
            }
            Ok(Some(_)) => tracing::debug!("run input after start ignored"),
            Ok(None) => return,
            Err(status) => {
                tracing::debug!(code = ?status.code(), "run caller went away");
                cancel.cancel();
                return;
            }
        }
    }
}

/// One run's answer: the environment's frames as proto, ending after
/// `Finished`. Dropping it cancels the run's token and drops the frames
/// (which kills and reaps the run) and the input watcher.
struct ServedRun {
    frames: Frames,
    span: Span,
    frames_sent: u64,
    finished: bool,
    _cancel_on_drop: DropGuard,
    _watcher: AbortOnDropHandle<()>,
}

impl ServedRun {
    fn record_finished(&self, finished: &Finished) {
        let outcome = match &finished.outcome {
            Outcome::Succeeded { .. } => "succeeded",
            Outcome::Failed { .. } => "failed",
            Outcome::Cancelled => "cancelled",
            Outcome::TimedOut => "timed_out",
        };
        self.span.record("outcome", outcome);
    }
}

impl Stream for ServedRun {
    type Item = Result<proto::RunFrame, Status>;

    fn poll_next(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.finished {
            return Poll::Ready(None);
        }
        let _entered = this.span.enter();
        match this.frames.poll_next_unpin(context) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(None) => {
                // The environment broke its contract: no `Finished`.
                this.finished = true;
                this.span.record("frames", this.frames_sent);
                tracing::warn!("run ended without finishing");
                Poll::Ready(Some(Err(error_status::<CodeExecutionErrors>(
                    ErrorCode::Internal,
                    "the run ended without finishing",
                ))))
            }
            Poll::Ready(Some(frame)) => {
                this.frames_sent += 1;
                if let Frame::Finished(finished) = &frame {
                    this.finished = true;
                    this.span.record("frames", this.frames_sent);
                    this.record_finished(finished);
                }
                Poll::Ready(Some(Ok(frame.into())))
            }
        }
    }
}
