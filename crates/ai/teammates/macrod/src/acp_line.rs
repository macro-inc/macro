//! One typed reading of an ACP message crossing the agent's stdio, shared by
//! everything that watches the wire: the running-turn count, the herdr tap
//! and the runtime self-knowledge.
//!
//! The JSON-RPC envelope decides what a message is. Params decode into the
//! ACP schema types; params that don't are logged here and read as absent,
//! so a mistyped field never passes for an empty one.

use agent_client_protocol::schema::v1::{
    ContentBlock, LoadSessionRequest, NewSessionRequest, PromptRequest, Request as RpcRequest,
    RequestId, RequestPermissionRequest, Response as RpcResponse, ResumeSessionRequest, SessionId,
    SessionNotification,
};
use agent_client_protocol::{
    JsonRpcMessage as _, LineDirection, RawJsonRpcMessage, RawJsonRpcParams,
};
use serde::de::DeserializeOwned;

#[cfg(test)]
mod test;

/// A message the client sent the agent.
#[derive(Debug)]
pub(crate) enum ToAgent {
    /// `session/new`.
    NewSession {
        id: RequestId,
        request: Option<NewSessionRequest>,
    },
    /// `session/load`.
    LoadSession(Option<LoadSessionRequest>),
    /// `session/resume`.
    ResumeSession(Option<ResumeSessionRequest>),
    /// `session/prompt`, which starts a turn.
    Prompt {
        id: RequestId,
        request: Option<PromptRequest>,
    },
    /// The client answered one of the agent's requests.
    Answer { id: RequestId },
    /// Any other request or notification.
    Other,
}

/// A message the agent sent the client.
#[derive(Debug)]
pub(crate) enum FromAgent {
    /// `session/update`. The update itself stays as sent: herdr windows show
    /// it verbatim, including kinds newer than this schema.
    Update {
        session: SessionId,
        update: serde_json::Value,
    },
    /// `session/request_permission`.
    PermissionAsked {
        id: RequestId,
        request: Box<RequestPermissionRequest>,
    },
    /// The agent answered the client's request `id`. Only the request says
    /// what the result holds, so it stays raw until the reader matches it.
    Answer {
        id: RequestId,
        result: Result<serde_json::Value, agent_client_protocol::Error>,
    },
    /// Any other request or notification.
    Other,
}

/// One line read off the agent's stdio.
#[derive(Debug)]
pub(crate) enum Line {
    ToAgent(ToAgent),
    FromAgent(FromAgent),
    /// Stderr, or a line that is not a JSON-RPC message.
    Other,
}

impl Line {
    /// Read one line crossing the agent's stdio in `direction`.
    pub(crate) fn read(line: &str, direction: LineDirection) -> Self {
        if direction == LineDirection::Stderr {
            return Self::Other;
        }
        let Ok(message) = serde_json::from_str::<RawJsonRpcMessage>(line) else {
            return Self::Other;
        };
        match direction {
            LineDirection::Stdin => Self::ToAgent(ToAgent::read(message)),
            LineDirection::Stdout => Self::FromAgent(FromAgent::read(message)),
            LineDirection::Stderr => Self::Other,
        }
    }
}

impl ToAgent {
    pub(crate) fn read(message: RawJsonRpcMessage) -> Self {
        match message {
            RawJsonRpcMessage::Request(request) => {
                let method = &*request.method;
                let id = request.id.clone();
                if NewSessionRequest::matches_method(method) {
                    Self::NewSession {
                        id,
                        request: params(request),
                    }
                } else if LoadSessionRequest::matches_method(method) {
                    Self::LoadSession(params(request))
                } else if ResumeSessionRequest::matches_method(method) {
                    Self::ResumeSession(params(request))
                } else if PromptRequest::matches_method(method) {
                    Self::Prompt {
                        id,
                        request: params(request),
                    }
                } else {
                    Self::Other
                }
            }
            RawJsonRpcMessage::Response(
                RpcResponse::Result { id, .. } | RpcResponse::Error { id, .. },
            ) => Self::Answer { id },
            RawJsonRpcMessage::Notification(_) => Self::Other,
        }
    }
}

impl FromAgent {
    pub(crate) fn read(message: RawJsonRpcMessage) -> Self {
        match message {
            RawJsonRpcMessage::Request(request)
                if RequestPermissionRequest::matches_method(&request.method) =>
            {
                let id = request.id.clone();
                params(request)
                    .map(|permission| Self::PermissionAsked {
                        id,
                        request: Box::new(permission),
                    })
                    .unwrap_or(Self::Other)
            }
            RawJsonRpcMessage::Request(_) => Self::Other,
            RawJsonRpcMessage::Notification(notification)
                if SessionNotification::matches_method(&notification.method) =>
            {
                decode::<UpdateParams>(&notification.method, notification.params)
                    .map(|params| Self::Update {
                        session: params.session_id,
                        update: params.update,
                    })
                    .unwrap_or(Self::Other)
            }
            RawJsonRpcMessage::Notification(_) => Self::Other,
            RawJsonRpcMessage::Response(RpcResponse::Result { id, result }) => Self::Answer {
                id,
                result: Ok(result),
            },
            RawJsonRpcMessage::Response(RpcResponse::Error { id, error }) => Self::Answer {
                id,
                result: Err(error),
            },
        }
    }
}

/// The text a person would read in a prompt: its text blocks, and each
/// linked resource as `@path`.
pub(crate) fn prompt_text(prompt: &[ContentBlock]) -> String {
    prompt
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text(text) => Some(text.text.clone()),
            ContentBlock::ResourceLink(link) => Some(format!(
                "@{}",
                link.uri.strip_prefix("file://").unwrap_or(&link.uri)
            )),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Decode an answer's result as the response type its request expects,
/// logging a result that does not fit.
pub(crate) fn result<Response: DeserializeOwned>(
    method: &str,
    result: &serde_json::Value,
) -> Option<Response> {
    serde_json::from_value(result.clone())
        .inspect_err(|error| {
            tracing::warn!(method, category = ?error.classify(), "an ACP result does not fit its schema");
        })
        .ok()
}

/// The `session/update` envelope: the session typed, the update as sent.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateParams {
    session_id: SessionId,
    update: serde_json::Value,
}

fn params<Params: DeserializeOwned>(request: RpcRequest<RawJsonRpcParams>) -> Option<Params> {
    let RpcRequest { method, params, .. } = request;
    decode(&method, params)
}

fn decode<Params: DeserializeOwned>(
    method: &str,
    params: Option<RawJsonRpcParams>,
) -> Option<Params> {
    let value = params.map_or(serde_json::Value::Null, RawJsonRpcParams::into_value);
    serde_json::from_value(value)
        .inspect_err(|error| {
            // serde's message can quote a value, which may be prompt text.
            tracing::warn!(method, category = ?error.classify(), "ACP params do not fit their schema");
        })
        .ok()
}
