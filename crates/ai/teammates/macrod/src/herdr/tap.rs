//! Reads the per-session story out of the ACP messages crossing the
//! harness's stdio. The harness serves every session over one process, so
//! the tap follows request ids to learn which session a response closes.

use std::collections::HashMap;
use std::fmt;

use agent_client_protocol::schema::v1::{
    Meta, NewSessionResponse, PermissionOption, PromptResponse, RequestId, StopReason,
};
use agent_session_core::model::{AgentSessionId, MACRO_AGENT_SESSION_META_KEY};
use serde_json::Value;
use {
    agent_session_core::model::AgentSessionId,
    agent_session_core::model::MACRO_AGENT_SESSION_META_KEY,
};

use crate::acp_line::{self, FromAgent, Line, ToAgent};

#[cfg(test)]
mod test;

/// Something that happened to one ACP session.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TapEvent {
    /// The agent is serving a session: `session/new` answered, or a
    /// `session/load`/`session/resume` named it.
    Opened {
        /// The ACP session id.
        session: String,
        /// The Macro session, when the service named it in `_meta`.
        macro_session: Option<AgentSessionId>,
    },
    /// A prompt went to the agent.
    Prompted {
        /// The ACP session id.
        session: String,
        /// The prompt's text blocks, joined.
        text: String,
    },
    /// The agent streamed a `session/update`.
    Update {
        /// The ACP session id.
        session: String,
        /// The notification's `update` object.
        update: Value,
    },
    /// The agent answered a prompt.
    TurnEnded {
        /// The ACP session id.
        session: String,
        /// How the turn ended.
        ended: TurnEnd,
    },
    /// The agent asked permission for a tool call.
    PermissionAsked {
        /// The ACP session id.
        session: String,
        /// The agent's JSON-RPC request id, which the answer must echo.
        request_id: RequestId,
        /// The tool call's title, when it has one.
        title: Option<String>,
        /// The choices the agent offered.
        options: Vec<PermissionOption>,
    },
    /// The client answered the agent's permission request.
    PermissionAnswered {
        /// The ACP session id.
        session: String,
    },
}

/// How the agent answered a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TurnEnd {
    /// The agent stopped for this reason.
    Stopped(StopReason),
    /// The prompt failed with a JSON-RPC error.
    Failed,
}

impl fmt::Display for TurnEnd {
    /// The stop reason as ACP spells it (`end_turn`), or `error`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stopped(reason) => match serde_json::to_value(reason) {
                Ok(Value::String(reason)) => formatter.write_str(&reason),
                _ => write!(formatter, "{reason:?}"),
            },
            Self::Failed => formatter.write_str("error"),
        }
    }
}

/// Correlation state across lines.
#[derive(Debug, Default)]
pub(crate) struct WireTap {
    /// `session/new` requests awaiting their answer, by request id.
    opening: HashMap<RequestId, Option<AgentSessionId>>,
    /// `session/prompt` requests awaiting their answer, by request id.
    prompts: HashMap<RequestId, String>,
    /// Permission requests from the agent awaiting an answer, by request id.
    permissions: HashMap<RequestId, String>,
}

impl WireTap {
    /// Observe one line. Stderr, lines that are not JSON-RPC and traffic
    /// this tap does not follow produce nothing.
    pub(crate) fn observe(&mut self, line: &Line) -> Vec<TapEvent> {
        match line {
            Line::ToAgent(message) => self.client_sent(message),
            Line::FromAgent(message) => self.agent_sent(message),
            Line::Other => Vec::new(),
        }
    }

    fn client_sent(&mut self, message: &ToAgent) -> Vec<TapEvent> {
        match message {
            ToAgent::NewSession { id, request } => {
                let macro_session = request
                    .as_ref()
                    .and_then(|request| macro_session(request.meta.as_ref()));
                self.opening.insert(id.clone(), macro_session);
                Vec::new()
            }
            ToAgent::LoadSession(Some(request)) => vec![TapEvent::Opened {
                session: request.session_id.to_string(),
                macro_session: macro_session(request.meta.as_ref()),
            }],
            ToAgent::ResumeSession(Some(request)) => vec![TapEvent::Opened {
                session: request.session_id.to_string(),
                macro_session: macro_session(request.meta.as_ref()),
            }],
            ToAgent::Prompt {
                id,
                request: Some(request),
            } => {
                let session = request.session_id.to_string();
                self.prompts.insert(id.clone(), session.clone());
                vec![TapEvent::Prompted {
                    session,
                    text: acp_line::prompt_text(&request.prompt),
                }]
            }
            ToAgent::Answer { id } => self
                .permissions
                .remove(id)
                .map(|session| vec![TapEvent::PermissionAnswered { session }])
                .unwrap_or_default(),
            ToAgent::LoadSession(None)
            | ToAgent::ResumeSession(None)
            | ToAgent::Prompt { request: None, .. }
            | ToAgent::Other => Vec::new(),
        }
    }

    fn agent_sent(&mut self, message: &FromAgent) -> Vec<TapEvent> {
        match message {
            FromAgent::Update { session, update } => vec![TapEvent::Update {
                session: session.to_string(),
                update: update.clone(),
            }],
            FromAgent::PermissionAsked { id, request } => {
                let session = request.session_id.to_string();
                self.permissions.insert(id.clone(), session.clone());
                vec![TapEvent::PermissionAsked {
                    session,
                    request_id: id.clone(),
                    title: request.tool_call.fields.title.clone(),
                    options: request.options.clone(),
                }]
            }
            FromAgent::Answer { id, result } => self.agent_answered(id, result),
            FromAgent::Other => Vec::new(),
        }
    }

    fn agent_answered(
        &mut self,
        id: &RequestId,
        result: &Result<Value, agent_client_protocol::Error>,
    ) -> Vec<TapEvent> {
        if let Some(macro_session) = self.opening.remove(id) {
            return result
                .as_ref()
                .ok()
                .and_then(|result| acp_line::result::<NewSessionResponse>("session/new", result))
                .map(|opened| {
                    vec![TapEvent::Opened {
                        session: opened.session_id.to_string(),
                        macro_session,
                    }]
                })
                .unwrap_or_default();
        }
        if let Some(session) = self.prompts.remove(id) {
            let ended = match result {
                Ok(result) => match acp_line::result::<PromptResponse>("session/prompt", result) {
                    Some(answer) => TurnEnd::Stopped(answer.stop_reason),
                    None => TurnEnd::Failed,
                },
                Err(_) => TurnEnd::Failed,
            };
            return vec![TapEvent::TurnEnded { session, ended }];
        }
        Vec::new()
    }
}

fn macro_session(meta: Option<&Meta>) -> Option<AgentSessionId> {
    let raw = meta?.get(MACRO_AGENT_SESSION_META_KEY)?.as_str()?;
    uuid::Uuid::parse_str(raw)
        .ok()
        .map(AgentSessionId::new_from_uuid)
}
