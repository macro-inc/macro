//! Thin async Tokio shell around [`macrod_core::mux::MuxRouter`].
//!
//! Multiplexes ACP traffic between an optional primary ACP subprocess and
//! in-process adopted sessions (`adopted:<uuid>`), merging `session/list`
//! responses within [`TurnPollingPolicy::DEFAULT.adopted_list_timeout`].

use std::sync::Arc;

use agent_client_protocol::schema::v1::{
    ListSessionsResponse, LoadSessionRequest, PromptRequest, RequestId,
    SetSessionConfigOptionRequest,
};
use agent_client_protocol::{Error, ErrorCode, JsonRpcMessage as _, RawJsonRpcMessage};
use agent_runtime_protocol_core::credential::{
    SESSION_CREDENTIAL_METHOD, SessionCredentialResponse,
};
use macrod_core::domain::TurnPollingPolicy;
use macrod_core::mux::{InboundDecision, MuxRouter, PrimaryIntercept, merge_session_list_values};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::adopted::{AdoptedSessionManager, OutboundAttachment};

#[cfg(test)]
mod test;

/// What [`AcpMux::route_from_service`] decided for an inbound gateway frame.
#[derive(Debug)]
pub(crate) enum RouteAction {
    /// Forward the frame untouched to the primary ACP harness subprocess.
    ForwardToPrimary(RawJsonRpcMessage),
    /// Handled in-process by `AcpMux` or [`AdoptedSessionManager`].
    Handled,
}

/// Async Tokio shell wrapping [`MuxRouter`] and [`AdoptedSessionManager`].
pub(crate) struct AcpMux {
    router: MuxRouter,
    adopted: Arc<AdoptedSessionManager>,
    in_flight: JoinSet<()>,
    out_tx: mpsc::UnboundedSender<RawJsonRpcMessage>,
    out_rx: mpsc::UnboundedReceiver<RawJsonRpcMessage>,
    _attachment: OutboundAttachment,
}

impl AcpMux {
    /// Create a multiplexer bound to `adopted`. When `has_primary` is false,
    /// `AcpMux` serves `initialize` and `session/list` directly in-process
    /// (MCP-only / remote-control-only mode).
    pub(crate) fn new(adopted: Arc<AdoptedSessionManager>, has_primary: bool) -> Self {
        let (out_tx, out_rx) = mpsc::unbounded_channel();
        let attachment = adopted.attach_outbound(out_tx.clone());
        Self {
            router: MuxRouter::new(has_primary, crate::update::VERSION),
            adopted,
            in_flight: JoinSet::new(),
            out_tx,
            out_rx,
            _attachment: attachment,
        }
    }

    /// Receive the next outbound ACP frame produced in-process (adopted
    /// session updates/requests or synthesized responses).
    pub(crate) async fn next_outbound(&mut self) -> Option<RawJsonRpcMessage> {
        self.out_rx.recv().await
    }

    /// Reap completed background request tasks without blocking.
    pub(crate) fn reap_completed(&mut self) {
        while self.in_flight.try_join_next().is_some() {}
    }

    /// Cancel and drain all in-flight in-process request tasks (used on handoff
    /// or bridge shutdown).
    #[cfg(unix)]
    pub(crate) async fn shutdown_tasks(&mut self) {
        self.in_flight.shutdown().await;
    }

    /// Route one inbound ACP frame from Macro's runtime gateway.
    pub(crate) fn route_from_service(&mut self, frame: RawJsonRpcMessage) -> RouteAction {
        self.reap_completed();
        let adopted_ref = &self.adopted;
        match self
            .router
            .route_from_service(frame, |id| adopted_ref.is_pending_request(id))
        {
            InboundDecision::ForwardToPrimary(frame) => RouteAction::ForwardToPrimary(frame),
            InboundDecision::DeliverAdoptedResponse { id, answer } => {
                self.adopted.answered(&id, answer);
                RouteAction::Handled
            }
            InboundDecision::CancelAdopted(session_id) => {
                self.adopted.cancel(session_id);
                RouteAction::Handled
            }
            InboundDecision::ListAdoptedOnly { id, cwd } => {
                let adopted = Arc::clone(&self.adopted);
                let out_tx = self.out_tx.clone();
                self.in_flight.spawn(async move {
                    let result = match tokio::time::timeout(
                        TurnPollingPolicy::DEFAULT.adopted_list_timeout,
                        adopted.list_sessions(cwd.as_deref()),
                    )
                    .await
                    {
                        Ok(listed) => listed.and_then(|listed| {
                            serde_json::to_value(listed).map_err(Error::into_internal_error)
                        }),
                        Err(_) => {
                            tracing::warn!(
                                "listing adopted sessions timed out in remote-control-only mode"
                            );
                            Ok(serde_json::json!({ "sessions": [] }))
                        }
                    };
                    send_response(&out_tx, id, result);
                });
                RouteAction::Handled
            }
            InboundDecision::HandleAdoptedRequest {
                id,
                session_id: _,
                method,
                params,
            } => {
                let adopted = Arc::clone(&self.adopted);
                let out_tx = self.out_tx.clone();
                self.in_flight.spawn(async move {
                    let result = handle_adopted_request(&adopted, &method, params).await;
                    send_response(&out_tx, id, result);
                });
                RouteAction::Handled
            }
            InboundDecision::RespondImmediately(response) => {
                let _ = self.out_tx.send(response);
                RouteAction::Handled
            }
            InboundDecision::Ignored => RouteAction::Handled,
        }
    }

    /// Inspect and optionally transform or intercept one JSON-RPC frame written
    /// by the primary ACP subprocess before it goes to Macro's runtime gateway.
    ///
    /// Returns `Some(frame)` to forward immediately, or `None` when `AcpMux`
    /// intercepted the frame to merge it asynchronously into `next_outbound()`.
    pub(crate) fn intercept_primary_frame(
        &mut self,
        frame: RawJsonRpcMessage,
    ) -> Option<RawJsonRpcMessage> {
        self.reap_completed();
        match self.router.intercept_primary_frame(frame) {
            PrimaryIntercept::Forward(frame) => Some(frame),
            PrimaryIntercept::MergeSessionList {
                id,
                primary_result,
                cwd,
            } => {
                let adopted = Arc::clone(&self.adopted);
                let out_tx = self.out_tx.clone();
                self.in_flight.spawn(async move {
                    let merged = merge_session_list(primary_result, &adopted, cwd.as_deref()).await;
                    send_response(&out_tx, id, Ok(merged));
                });
                None
            }
            PrimaryIntercept::FallbackSessionListOnError {
                id,
                primary_error,
                cwd,
            } => {
                // A primary harness that does not implement `session/list`
                // itself must not hide live adopted sessions.
                let adopted = Arc::clone(&self.adopted);
                let out_tx = self.out_tx.clone();
                self.in_flight.spawn(async move {
                    let timeout = TurnPollingPolicy::DEFAULT.adopted_list_timeout;
                    let response =
                        match tokio::time::timeout(timeout, adopted.list_sessions(cwd.as_deref()))
                            .await
                        {
                            Ok(Ok(listed)) => {
                                serde_json::to_value(listed).map_err(Error::into_internal_error)
                            }
                            Ok(Err(_)) | Err(_) => Err(primary_error),
                        };
                    send_response(&out_tx, id, response);
                });
                None
            }
        }
    }
}

async fn handle_adopted_request(
    adopted: &Arc<AdoptedSessionManager>,
    method: &str,
    params: Value,
) -> Result<Value, Error> {
    if LoadSessionRequest::matches_method(method) {
        let request: LoadSessionRequest = serde_json::from_value(params)
            .map_err(|error| Error::new(ErrorCode::InvalidParams.into(), error.to_string()))?;
        adopted.load_session(request).await
    } else if PromptRequest::matches_method(method) {
        let request: PromptRequest = serde_json::from_value(params)
            .map_err(|error| Error::new(ErrorCode::InvalidParams.into(), error.to_string()))?;
        adopted.prompt(request).await
    } else if SetSessionConfigOptionRequest::matches_method(method) {
        Err(Error::new(
            ErrorCode::InvalidParams.into(),
            "adopted sessions do not support configuration options",
        ))
    } else if method == SESSION_CREDENTIAL_METHOD {
        serde_json::to_value(SessionCredentialResponse::default())
            .map_err(Error::into_internal_error)
    } else {
        Err(Error::new(
            ErrorCode::MethodNotFound.into(),
            format!("{method} is not supported for adopted sessions"),
        ))
    }
}

async fn merge_session_list(
    primary_result: Value,
    adopted: &AdoptedSessionManager,
    cwd: Option<&std::path::Path>,
) -> Value {
    let timeout = TurnPollingPolicy::DEFAULT.adopted_list_timeout;
    let adopted_sessions = match tokio::time::timeout(timeout, adopted.list_sessions(cwd)).await {
        Ok(Ok(ListSessionsResponse { sessions, .. })) => sessions,
        Ok(Err(error)) => {
            tracing::warn!(error = %error.message, "could not list adopted sessions for merge");
            return primary_result;
        }
        Err(_) => {
            tracing::warn!("timed out listing adopted sessions for merge; returning primary list");
            return primary_result;
        }
    };
    merge_session_list_values(primary_result, adopted_sessions)
}

fn send_response(
    out_tx: &mpsc::UnboundedSender<RawJsonRpcMessage>,
    id: RequestId,
    result: Result<Value, Error>,
) {
    let _ = out_tx.send(RawJsonRpcMessage::response(id, result));
}
