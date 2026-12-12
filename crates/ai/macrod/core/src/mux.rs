//! Pure zero-I/O ACP session multiplexer state machine.
//!
//! Routes frames between an optional primary ACP subprocess and in-process
//! adopted sessions (`adopted:<uuid>`). All async task spawning, timeouts, and
//! channel I/O stay in the thin `macrod_cli::acp_mux` shell.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use agent_client_protocol::schema::v1::{
    CancelNotification, InitializeRequest, ListSessionsRequest, LoadSessionRequest,
    NewSessionRequest, Notification as RpcNotification, PromptRequest, Request as RpcRequest,
    RequestId, Response as RpcResponse, ResumeSessionRequest, SessionInfo,
    SetSessionConfigOptionRequest,
};
use agent_client_protocol::{Error, ErrorCode, JsonRpcMessage as _, RawJsonRpcMessage};
use agent_runtime_protocol_core::credential::SESSION_CREDENTIAL_METHOD;
use serde_json::{Map, Value, json};

use crate::domain::{AcpSessionId, AdoptedRequestId, AdoptedSessionId};

/// Decision returned by [`MuxRouter::route_from_service`] for one inbound ACP
/// frame arriving from Macro's runtime gateway.
#[derive(Debug)]
pub enum InboundDecision {
    /// Forward the frame untouched to the primary ACP subprocess.
    ForwardToPrimary(RawJsonRpcMessage),
    /// Deliver a client response back to an adopted agent->client request.
    DeliverAdoptedResponse {
        id: RequestId,
        answer: Result<Value, Error>,
    },
    /// Cancel an adopted session (`session/cancel`).
    CancelAdopted(AdoptedSessionId),
    /// Answer `session/list` directly from adopted sessions (no primary harness).
    ListAdoptedOnly { id: RequestId, cwd: Option<PathBuf> },
    /// Handle an adopted-session JSON-RPC request asynchronously.
    HandleAdoptedRequest {
        id: RequestId,
        session_id: AdoptedSessionId,
        method: String,
        params: Value,
    },
    /// Send a synthesized JSON-RPC response immediately without spawning a task.
    RespondImmediately(RawJsonRpcMessage),
    /// Drop / ignore frame (e.g. notification for an adopted session or no primary).
    Ignored,
}

/// Decision returned by [`MuxRouter::intercept_primary_frame`] for one frame
/// written by the primary ACP subprocess before forwarding to Macro.
#[derive(Debug)]
pub enum PrimaryIntercept {
    /// Forward the (possibly capability-enriched) frame immediately.
    Forward(RawJsonRpcMessage),
    /// Merge adopted sessions into the primary `session/list` result and send
    /// the combined response under `id`.
    MergeSessionList {
        id: RequestId,
        primary_result: Value,
        cwd: Option<PathBuf>,
    },
    /// Primary `session/list` returned an error; fall back to adopted sessions
    /// (returning `primary_error` if adopted listing also fails/times out).
    FallbackSessionListOnError {
        id: RequestId,
        primary_error: Error,
        cwd: Option<PathBuf>,
    },
}

/// Pure ACP multiplexing state machine tracking in-flight `initialize` and
/// `session/list` request IDs sent to the primary subprocess.
#[derive(Debug)]
pub struct MuxRouter {
    has_primary: bool,
    /// The macrod version reported when macrod answers `initialize` itself.
    version: &'static str,
    pending_initialize: HashSet<RequestId>,
    pending_list: HashMap<RequestId, Option<PathBuf>>,
}

impl MuxRouter {
    #[must_use]
    pub fn new(has_primary: bool, version: &'static str) -> Self {
        Self {
            has_primary,
            version,
            pending_initialize: HashSet::new(),
            pending_list: HashMap::new(),
        }
    }

    #[must_use]
    pub const fn has_primary(&self) -> bool {
        self.has_primary
    }

    /// Classify and route one inbound ACP frame from Macro's runtime gateway.
    ///
    /// `is_adopted_request_pending` lets the caller confirm whether an
    /// incoming response ID matches a live pending adopted request (in addition
    /// to the `macrod-adopted-` prefix check).
    pub fn route_from_service(
        &mut self,
        frame: RawJsonRpcMessage,
        is_adopted_request_pending: impl Fn(&RequestId) -> bool,
    ) -> InboundDecision {
        match frame {
            RawJsonRpcMessage::Response(response) => {
                self.route_response(response, is_adopted_request_pending)
            }
            RawJsonRpcMessage::Notification(notification) => self.route_notification(notification),
            RawJsonRpcMessage::Request(request) => self.route_request(request),
        }
    }

    /// Inspect one frame written by the primary ACP subprocess before it goes
    /// to Macro's runtime gateway.
    pub fn intercept_primary_frame(&mut self, frame: RawJsonRpcMessage) -> PrimaryIntercept {
        match frame {
            RawJsonRpcMessage::Response(RpcResponse::Result { id, mut result }) => {
                if self.pending_initialize.remove(&id) {
                    ensure_initialize_capabilities(&mut result);
                    return PrimaryIntercept::Forward(RawJsonRpcMessage::Response(
                        RpcResponse::Result { id, result },
                    ));
                }
                if let Some(cwd) = self.pending_list.remove(&id) {
                    return PrimaryIntercept::MergeSessionList {
                        id,
                        primary_result: result,
                        cwd,
                    };
                }
                PrimaryIntercept::Forward(RawJsonRpcMessage::Response(RpcResponse::Result {
                    id,
                    result,
                }))
            }
            RawJsonRpcMessage::Response(RpcResponse::Error { id, error }) => {
                self.pending_initialize.remove(&id);
                if let Some(cwd) = self.pending_list.remove(&id) {
                    return PrimaryIntercept::FallbackSessionListOnError {
                        id,
                        primary_error: error,
                        cwd,
                    };
                }
                PrimaryIntercept::Forward(RawJsonRpcMessage::Response(RpcResponse::Error {
                    id,
                    error,
                }))
            }
            other => PrimaryIntercept::Forward(other),
        }
    }

    fn route_response(
        &mut self,
        response: RpcResponse<Value>,
        is_adopted_request_pending: impl Fn(&RequestId) -> bool,
    ) -> InboundDecision {
        let (id, answer) = match &response {
            RpcResponse::Result { id, result } => (id.clone(), Ok(result.clone())),
            RpcResponse::Error { id, error } => (id.clone(), Err(error.clone())),
        };
        if AdoptedRequestId::is_adopted_request_id(&id) || is_adopted_request_pending(&id) {
            return InboundDecision::DeliverAdoptedResponse { id, answer };
        }
        if self.has_primary {
            InboundDecision::ForwardToPrimary(RawJsonRpcMessage::Response(response))
        } else {
            InboundDecision::Ignored
        }
    }

    fn route_notification(
        &mut self,
        notification: RpcNotification<agent_client_protocol::RawJsonRpcParams>,
    ) -> InboundDecision {
        let params_val = notification
            .params
            .as_ref()
            .map(|params| params.clone().into_value())
            .unwrap_or(Value::Null);
        if CancelNotification::matches_method(&notification.method)
            && let Ok(cancel) = serde_json::from_value::<CancelNotification>(params_val.clone())
            && let Ok(AcpSessionId::Adopted(adopted_id)) = AcpSessionId::parse(&cancel.session_id.0)
        {
            return InboundDecision::CancelAdopted(adopted_id);
        }
        if let Some(raw_id) = session_id_from_value(&params_val)
            && raw_id.starts_with(crate::domain::ADOPTED_SESSION_PREFIX)
        {
            return InboundDecision::Ignored;
        }
        if self.has_primary {
            InboundDecision::ForwardToPrimary(RawJsonRpcMessage::Notification(notification))
        } else {
            InboundDecision::Ignored
        }
    }

    fn route_request(
        &mut self,
        request: RpcRequest<agent_client_protocol::RawJsonRpcParams>,
    ) -> InboundDecision {
        let method = request.method.as_ref();
        let params_val = request
            .params
            .as_ref()
            .map(|params| params.clone().into_value())
            .unwrap_or(Value::Null);

        if InitializeRequest::matches_method(method) {
            if self.has_primary {
                self.pending_initialize.insert(request.id.clone());
                return InboundDecision::ForwardToPrimary(RawJsonRpcMessage::Request(request));
            }
            return InboundDecision::RespondImmediately(RawJsonRpcMessage::response(
                request.id,
                Ok(mcp_only_initialize_result(self.version)),
            ));
        }

        if ListSessionsRequest::matches_method(method) {
            let cwd = serde_json::from_value::<ListSessionsRequest>(params_val)
                .ok()
                .and_then(|req| req.cwd);
            if self.has_primary {
                self.pending_list.insert(request.id.clone(), cwd);
                return InboundDecision::ForwardToPrimary(RawJsonRpcMessage::Request(request));
            }
            return InboundDecision::ListAdoptedOnly {
                id: request.id,
                cwd,
            };
        }

        if NewSessionRequest::matches_method(method) {
            if self.has_primary {
                return InboundDecision::ForwardToPrimary(RawJsonRpcMessage::Request(request));
            }
            return InboundDecision::RespondImmediately(RawJsonRpcMessage::response(
                request.id,
                Err(Error::new(
                    ErrorCode::MethodNotFound.into(),
                    "no primary ACP harness is configured; macrod is running in remote-control-only mode",
                )),
            ));
        }

        if let Some(raw_session_id) = session_id_from_value(&params_val)
            && raw_session_id.starts_with(crate::domain::ADOPTED_SESSION_PREFIX)
        {
            return match AdoptedSessionId::parse(raw_session_id) {
                Ok(session_id) => InboundDecision::HandleAdoptedRequest {
                    id: request.id,
                    session_id,
                    method: request.method.to_string(),
                    params: params_val,
                },
                Err(_) => InboundDecision::RespondImmediately(RawJsonRpcMessage::response(
                    request.id,
                    Err(Error::new(
                        ErrorCode::InvalidParams.into(),
                        format!("invalid adopted session id `{raw_session_id}`"),
                    )),
                )),
            };
        }

        if self.has_primary {
            return InboundDecision::ForwardToPrimary(RawJsonRpcMessage::Request(request));
        }

        let error = if LoadSessionRequest::matches_method(method)
            || PromptRequest::matches_method(method)
            || SetSessionConfigOptionRequest::matches_method(method)
            || ResumeSessionRequest::matches_method(method)
            || method == SESSION_CREDENTIAL_METHOD
        {
            Error::new(
                ErrorCode::InvalidParams.into(),
                "no primary ACP harness is configured; only adopted sessions are available",
            )
        } else {
            Error::new(
                ErrorCode::MethodNotFound.into(),
                format!("{method} is not supported in remote-control-only mode"),
            )
        };
        InboundDecision::RespondImmediately(RawJsonRpcMessage::response(request.id, Err(error)))
    }
}

/// Ensure `initialize` advertises `loadSession: true` and
/// `sessionCapabilities.list: {}` so Macro always enables `session/list` and
/// `session/load` for adopted sessions.
pub fn ensure_initialize_capabilities(result: &mut Value) {
    let Some(root) = result.as_object_mut() else {
        return;
    };
    let capabilities = root
        .entry("agentCapabilities")
        .or_insert_with(|| Value::Object(Map::new()));
    if !capabilities.is_object() {
        *capabilities = Value::Object(Map::new());
    }
    let Some(capabilities) = capabilities.as_object_mut() else {
        return;
    };
    capabilities.insert("loadSession".to_owned(), json!(true));
    let session_caps = capabilities
        .entry("sessionCapabilities")
        .or_insert_with(|| Value::Object(Map::new()));
    if !session_caps.is_object() {
        *session_caps = Value::Object(Map::new());
    }
    if let Some(session_caps) = session_caps.as_object_mut()
        && session_caps.get("list").is_none_or(Value::is_null)
    {
        session_caps.insert("list".to_owned(), json!({}));
    }
}

/// Synthesized `initialize` result when `macrod` runs without a primary ACP
/// subprocess (remote-control-only / MCP-only mode).
#[must_use]
pub fn mcp_only_initialize_result(version: &str) -> Value {
    json!({
        "protocolVersion": 1,
        "agentCapabilities": {
            "loadSession": true,
            "sessionCapabilities": {"list": {}},
            "promptCapabilities": {
                "image": false,
                "audio": false,
                "embeddedContext": false,
            },
        },
        "authMethods": [],
        "agentInfo": {
            "name": "macrod-adopted",
            "version": version,
        },
    })
}

/// Pure merge of adopted `SessionInfo` items into a primary `session/list`
/// JSON result, preserving primary entries and deduplicating by `sessionId`.
#[must_use]
pub fn merge_session_list_values(
    mut primary_result: Value,
    adopted_sessions: Vec<SessionInfo>,
) -> Value {
    if adopted_sessions.is_empty() {
        return primary_result;
    }
    let Some(root) = primary_result.as_object_mut() else {
        return json!({ "sessions": adopted_sessions });
    };
    let sessions = root
        .entry("sessions")
        .or_insert_with(|| Value::Array(Vec::new()));
    if !sessions.is_array() {
        *sessions = Value::Array(Vec::new());
    }
    if let Some(array) = sessions.as_array_mut() {
        let mut seen: HashSet<String> = array
            .iter()
            .filter_map(|item| item.get("sessionId").and_then(Value::as_str))
            .map(str::to_owned)
            .collect();
        for info in adopted_sessions {
            let id = info.session_id.0.to_string();
            if seen.insert(id)
                && let Ok(value) = serde_json::to_value(info)
            {
                array.push(value);
            }
        }
    }
    primary_result
}

/// Extract `params.sessionId` as a string slice, if present.
#[must_use]
pub fn session_id_from_value(params: &Value) -> Option<&str> {
    params.get("sessionId").and_then(Value::as_str)
}
