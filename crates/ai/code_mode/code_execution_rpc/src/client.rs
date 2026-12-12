//! The client: [`RemoteEnvironment`] implements [`ExecutionEnvironment`]
//! over the code execution service's gRPC API.
//!
//! It holds several lazily connected channels (none connects before its
//! first call, so a caller's startup never depends on the service) and
//! rotates through them, so a layer-4 load balancer's flow hashing spreads
//! one caller's runs over hosts. A run refused as busy is tried once more on
//! the next channel. Nothing ever falls back to running locally: a service
//! that can't be reached fails the run.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use code_execution_environment_core::{
    CheckError, CheckReport, CheckRequest, ExecutionEnvironment, ExecutionFailure, FailureCode,
    Finished, Frame, Frames, Outcome, RunRequest, StartError,
};
use futures::StreamExt;
use futures::stream::BoxStream;
use macro_rpc::client::{ConnectError, Credentials, Endpoint, Idempotency, traced};
use macro_rpc::error::RpcError;
use service_urls::{CodeExecutionServiceRpcIdentity, CodeExecutionServiceRpcUrl};
use tokio::time::Instant;
use tokio_util::sync::{CancellationToken, DropGuard};
use tonic::transport::Channel;

use crate::MAX_MESSAGE_BYTES;
use crate::errors::{
    CodeExecutionErrors, CodeExecutionRpcError, ErrorCode, check_error, start_error,
};
use crate::generated as proto;
use crate::generated::CodeExecutionServiceRpcClient;
use crate::server::RUN_DEADLINE_GRACE;

pub use macro_rpc::tls::InternalRpcCredentials;

/// How long a connect and TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a run may take to start (the service answering its headers,
/// after it took or booted a sandbox): longer than the service's own boot
/// timeout (15 s), so a slow cold boot fails on the service's side, not by
/// the harness giving up on it.
const START_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a check may take: queueing behind other checks, then `deno
/// check` itself.
const CHECK_TIMEOUT: Duration = Duration::from_secs(60);
/// What a run the service stopped answering fails with. Callers match on
/// "unavailable".
const UNAVAILABLE: &str = "code execution is unavailable; run it again shortly";

/// The code execution service as an [`ExecutionEnvironment`].
#[derive(Clone)]
pub struct RemoteEnvironment {
    clients: Arc<[CodeExecutionServiceRpcClient]>,
    next: Arc<AtomicUsize>,
}

impl std::fmt::Debug for RemoteEnvironment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RemoteEnvironment")
            .field("channels", &self.clients.len())
            .finish_non_exhaustive()
    }
}

impl RemoteEnvironment {
    /// The service at `url`, which must present a certificate of the CA
    /// naming `identity`, over `channels` channels (at least one), each
    /// presenting `credentials`. Makes no request.
    pub fn new(
        url: CodeExecutionServiceRpcUrl,
        identity: CodeExecutionServiceRpcIdentity,
        credentials: InternalRpcCredentials,
        channels: usize,
    ) -> Result<Self, ConnectError> {
        let endpoint = Endpoint {
            url: url.to_string(),
            credentials: Credentials::CaSigned {
                ca_bundle_pem: credentials.ca_bundle_pem,
                certificate_pem: credentials.certificate_pem,
                key_pem: credentials.private_key_pem,
                server_identity: identity.to_string(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        };
        let channels = (0..channels.max(1))
            .map(|_| macro_rpc::client::channel(&endpoint))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::over_channels(channels))
    }

    /// Over already built channels, used in turn (tests use in-memory ones).
    /// Empty: every call fails as unavailable.
    pub fn over_channels(channels: impl IntoIterator<Item = Channel>) -> Self {
        Self {
            clients: channels
                .into_iter()
                .map(|channel| {
                    CodeExecutionServiceRpcClient::new(traced(channel), MAX_MESSAGE_BYTES)
                })
                .collect(),
            next: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// The next channel's client in turn.
    fn client(&self) -> Option<&CodeExecutionServiceRpcClient> {
        let len = self.clients.len();
        if len == 0 {
            return None;
        }
        self.clients
            .get(self.next.fetch_add(1, Ordering::Relaxed) % len)
    }

    /// Open one run's stream on the next channel. Its input is `Start`,
    /// then `Cancel` once `cancel` is; it stays open until the returned
    /// guard drops (a closed input reads as nothing to the service, never as
    /// a cancel), and then ends, so the call's HTTP/2 stream is reset and the
    /// service kills a run still going.
    async fn start(
        &self,
        start: &proto::Start,
        deadline: Instant,
        cancel: &CancellationToken,
    ) -> Result<(RunAnswer, DropGuard), CodeExecutionRpcError> {
        let Some(client) = self.client() else {
            return Err(RpcError::Unavailable("no channels".to_owned()));
        };
        let open = CancellationToken::new();
        let guard = open.clone().drop_guard();
        let first = proto::RunInput {
            input: Some(proto::run_input::Input::Start(start.clone())),
        };
        let cancel = cancel.clone();
        let closed = open.clone();
        let cancel_input = futures::stream::once(async move {
            tokio::select! {
                () = cancel.cancelled_owned() => Some(proto::RunInput {
                    input: Some(proto::run_input::Input::Cancel(proto::Cancel {})),
                }),
                () = closed.cancelled_owned() => None,
            }
        })
        .filter_map(std::future::ready);
        let until_closed = futures::stream::once(open.cancelled_owned())
            .filter_map(|()| std::future::ready(None::<proto::RunInput>));
        let outgoing = futures::stream::once(std::future::ready(first))
            .chain(cancel_input)
            .chain(until_closed);
        let answer = client
            .run::<CodeExecutionErrors, _>(START_TIMEOUT, Some(deadline), outgoing)
            .await?;
        Ok((answer, guard))
    }
}

type RunAnswer = BoxStream<'static, Result<proto::RunFrame, CodeExecutionRpcError>>;

#[async_trait]
impl ExecutionEnvironment for RemoteEnvironment {
    async fn run(
        &self,
        request: RunRequest,
        cancel: CancellationToken,
    ) -> Result<Frames, StartError> {
        let deadline = Instant::now() + request.limits.deadline + RUN_DEADLINE_GRACE;
        let start = proto::Start::from(request);
        let answer = match self.start(&start, deadline, &cancel).await {
            Err(error) if error.code() == Some(ErrorCode::Busy) => {
                tracing::debug!("code execution host busy; trying the next channel");
                self.start(&start, deadline, &cancel).await
            }
            answer => answer,
        };
        let answer = answer.map_err(|error| {
            tracing::warn!(error = %error, "code execution run did not start");
            start_error(&error)
        })?;
        let (answer, open) = answer;
        Ok(frames(answer, open, cancel))
    }

    async fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        let request = proto::CheckRequest::from(request);
        let mut answer = self.check_once(request.clone()).await;
        if matches!(&answer, Err(error) if error.code() == Some(ErrorCode::Busy)) {
            tracing::debug!("code execution host busy; checking on the next channel");
            answer = self.check_once(request).await;
        }
        let answer = answer.map_err(|error| {
            tracing::warn!(error = %error, "code execution check failed");
            check_error(&error)
        })?;
        answer.try_into().map_err(|error| {
            tracing::warn!(error = %error, "code execution check answered outside the contract");
            CheckError::Unavailable
        })
    }
}

impl RemoteEnvironment {
    async fn check_once(
        &self,
        request: proto::CheckRequest,
    ) -> Result<proto::CheckResponse, CodeExecutionRpcError> {
        let Some(client) = self.client() else {
            return Err(RpcError::Unavailable("no channels".to_owned()));
        };
        client
            .check::<CodeExecutionErrors>(Idempotency::Idempotent, CHECK_TIMEOUT, request)
            .await
    }
}

/// The service's frames as the trait's, ending with exactly one
/// `Finished`. When the stream breaks before it (the connection is lost,
/// the deadline passes, an answer outside the contract), the run finishes
/// here: `Cancelled` when the caller had cancelled, `TimedOut` past the
/// deadline, otherwise failed as unavailable. Dropping the frames ends the
/// call's input and drops its answer, which resets the stream, and the
/// service kills the run.
fn frames(answer: RunAnswer, open: DropGuard, cancel: CancellationToken) -> Frames {
    let frames = futures::stream::unfold(Some((answer, open)), move |state| {
        let cancel = cancel.clone();
        async move {
            let (mut answer, open) = state?;
            // `Err(deadline_passed)`: the stream broke before `Finished`.
            let frame = match answer.next().await {
                Some(Ok(frame)) => Frame::try_from(frame).map_err(|error| {
                    tracing::warn!(error = %error, "code execution frame outside the contract");
                    false
                }),
                Some(Err(error)) => {
                    tracing::warn!(error = %error, "code execution run stream broke");
                    Err(matches!(error, RpcError::DeadlineExceeded))
                }
                None => {
                    tracing::warn!("code execution run stream ended without finishing");
                    Err(false)
                }
            };
            Some(match frame {
                Ok(frame @ Frame::Finished(_)) => (frame, None),
                Ok(frame) => (frame, Some((answer, open))),
                Err(deadline_passed) => (broken(&cancel, deadline_passed), None),
            })
        }
    });
    Box::pin(frames)
}

/// How a run whose stream broke finishes.
fn broken(cancel: &CancellationToken, deadline_passed: bool) -> Frame {
    let outcome = if cancel.is_cancelled() {
        Outcome::Cancelled
    } else if deadline_passed {
        Outcome::TimedOut
    } else {
        Outcome::Failed {
            error: ExecutionFailure::new(FailureCode::Internal, UNAVAILABLE),
        }
    };
    Frame::Finished(Finished {
        outcome,
        audit: None,
        usage: None,
        result_summarized_from_bytes: None,
    })
}
