//! Tells each new session's agent what macrod is and what it can do from
//! here. The first `session/prompt` of a session the agent created gains a
//! leading text block describing this runtime; loaded and resumed sessions
//! already carry it from their first turn. General Macro guidance stays in
//! the Macro MCP server's `SelfKnowledge` tool.

use std::collections::HashMap;

use agent_client_protocol::schema::v1::{
    ContentBlock, McpServer, NewSessionRequest, NewSessionResponse, PromptRequest, RequestId,
    Response as RpcResponse, TextContent,
};
use agent_client_protocol::{JsonRpcMessage as _, RawJsonRpcMessage, RawJsonRpcParams};
use agent_session::domain::model::MACRO_PERMISSION_POLICY_META_KEY;
use agent_session::domain::session::PermissionPolicy;
use serde_json::Value;

use crate::acp_line::{self, ToAgent};

#[cfg(test)]
mod test;

/// What one session was opened with, as far as its agent should know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionFacts {
    /// The directory the agent works in.
    pub(crate) workspace: String,
    /// Names of the MCP servers Macro forwarded to this session.
    pub(crate) mcp_servers: Vec<String>,
    /// Whether Macro approves the agent's tool permission requests itself.
    pub(crate) permission_bypass: bool,
}

/// Correlates `session/new` with its answer, then rewrites that session's
/// first prompt. The harness serves every session over one process, so
/// sessions are followed by request id until the agent names them.
#[derive(Debug, Default)]
pub(crate) struct SelfKnowledge {
    /// `session/new` requests awaiting their answer, by request id.
    opening: HashMap<RequestId, SessionFacts>,
    /// Sessions created but not yet prompted, by ACP session id.
    unprompted: HashMap<String, SessionFacts>,
}

impl SelfKnowledge {
    /// Observe a message on its way to the agent, prefixing the runtime
    /// section to a new session's first prompt.
    pub(crate) fn outbound(&mut self, message: &mut RawJsonRpcMessage) {
        let RawJsonRpcMessage::Request(rpc) = message else {
            return;
        };
        if !NewSessionRequest::matches_method(&rpc.method)
            && !PromptRequest::matches_method(&rpc.method)
        {
            return;
        }
        match ToAgent::read(message.clone()) {
            ToAgent::NewSession {
                id,
                request: Some(request),
            } => {
                self.opening.insert(id, session_facts(&request));
            }
            ToAgent::Prompt {
                request: Some(request),
                ..
            } => {
                let Some(facts) = self.unprompted.remove(&request.session_id.to_string()) else {
                    return;
                };
                let RawJsonRpcMessage::Request(rpc) = message else {
                    return;
                };
                if let Some(RawJsonRpcParams::Object(params)) = &mut rpc.params
                    && let Some(Value::Array(prompt)) = params.get_mut("prompt")
                {
                    let section = ContentBlock::Text(TextContent::new(render(&facts)));
                    prompt.insert(
                        0,
                        serde_json::to_value(section).expect("a text block is JSON"),
                    );
                }
            }
            _ => {}
        }
    }

    /// Observe a message from the agent, learning which session a
    /// `session/new` answer created.
    pub(crate) fn inbound(&mut self, message: &RawJsonRpcMessage) {
        let RawJsonRpcMessage::Response(response) = message else {
            return;
        };
        let (RpcResponse::Result { id, .. } | RpcResponse::Error { id, .. }) = response;
        let Some(facts) = self.opening.remove(id) else {
            return;
        };
        if let RpcResponse::Result { result, .. } = response
            && let Some(opened) = acp_line::result::<NewSessionResponse>("session/new", result)
        {
            self.unprompted.insert(opened.session_id.to_string(), facts);
        }
    }
}

fn session_facts(request: &NewSessionRequest) -> SessionFacts {
    let auto_accept: &'static str = PermissionPolicy::AutoAccept.into();
    SessionFacts {
        workspace: request.cwd.display().to_string(),
        mcp_servers: request
            .mcp_servers
            .iter()
            .filter_map(|server| match server {
                McpServer::Http(server) => Some(server.name.clone()),
                McpServer::Sse(server) => Some(server.name.clone()),
                McpServer::Stdio(server) => Some(server.name.clone()),
                _ => None,
            })
            .collect(),
        permission_bypass: request
            .meta
            .as_ref()
            .and_then(|meta| meta.get(MACRO_PERMISSION_POLICY_META_KEY))
            .and_then(Value::as_str)
            == Some(auto_accept),
    }
}

/// The runtime section, listing only what this session actually has.
pub(crate) fn render(facts: &SessionFacts) -> String {
    let mut lines = vec![
        "<macrod-runtime>".to_owned(),
        format!(
            "You are running through macrod {}, the Macro agent daemon on the operator's own {} machine. \
             Macro users reach you from Macro (channels, documents, agent sessions); each prompt arrives \
             through macrod, and your replies stream back to Macro.",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
        ),
    ];
    if !facts.workspace.is_empty() {
        lines.push(format!(
            "- Workspace: you work in `{}` on the operator's machine. Changes there are real.",
            facts.workspace
        ));
    }
    if !facts.mcp_servers.is_empty() {
        lines.push(format!(
            "- MCP servers forwarded from Macro: {}. Use them to read and act in the Macro workspace; \
             for questions about Macro itself, call its SelfKnowledge tool.",
            facts.mcp_servers.join(", ")
        ));
    }
    if facts.permission_bypass {
        lines.push(
            "- Permission bypass: Macro approves your tool permission requests automatically; \
             no one is asked before you run commands or edit files."
                .to_owned(),
        );
    }
    lines.push("</macrod-runtime>".to_owned());
    lines.join("\n")
}
