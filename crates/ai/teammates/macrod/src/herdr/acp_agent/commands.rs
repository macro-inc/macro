//! Native command discovery and completion at the ACP boundary. Herdr does
//! not expose a command catalog, so advertise the built-ins we can dispatch.

use agent_client_protocol::JsonRpcMessage as _;
use agent_client_protocol::schema::v1::{
    LoadSessionRequest, NewSessionRequest, RequestId, SessionId,
};

use super::{Adapter, Arc, TuiAgent, Value, json};

impl Adapter {
    /// Advertise after the successful response: the shared runtime router needs
    /// that response to bind a new ACP session before it can route notifications.
    pub(super) async fn respond_to_request(
        self: &Arc<Self>,
        id: RequestId,
        method: &str,
        params: Value,
    ) {
        let loading = LoadSessionRequest::matches_method(method)
            .then(|| params.get("sessionId").cloned())
            .flatten()
            .and_then(|session| serde_json::from_value::<SessionId>(session).ok());
        let result = self.request(method, params).await;
        let session = match &result {
            Ok(response) if NewSessionRequest::matches_method(method) => response
                .get("sessionId")
                .cloned()
                .and_then(|session| serde_json::from_value::<SessionId>(session).ok()),
            Ok(_) => loading,
            Err(_) => None,
        };
        self.respond(id, result);
        if let Some(session) = session {
            self.notify_update(&session.0, available(self.options.kind));
            // After the load's response, so Macro has the session open.
            if LoadSessionRequest::matches_method(method)
                && let Ok(loaded) = self.session(&session)
            {
                self.report_credential(&loaded);
            }
        }
    }
}

fn available(kind: TuiAgent) -> Value {
    let mut commands = vec![
        json!({"name": "compact", "description": "Compact the native session's context"}),
        json!({"name": "init", "description": "Create repository instructions with the native agent"}),
    ];
    match kind {
        TuiAgent::Claude => commands.extend([
            json!({
                "name": "fast",
                "description": "Set Claude fast mode; without an argument, opens its controls in Herdr",
                "input": {"hint": "on|off (optional)"},
            }),
            json!({
                "name": "effort",
                "description": "Set Claude's reasoning effort or view its current level in Herdr",
                "input": {"hint": "low|medium|high|xhigh|max|auto|status (optional)"},
            }),
        ]),
        TuiAgent::Codex => {
            commands.extend([
                json!({"name": "fast", "description": "Toggle Codex's fast service tier when available for the current model"}),
                json!({"name": "ultrafast", "description": "Toggle Codex's ultrafast service tier when available for the current model"}),
                json!({"name": "effort", "description": "Show or change this session's Codex reasoning effort in Macro", "input":{"hint":"low|medium|high|xhigh|max|ultra|default|status (optional)"}}),
                json!({"name": "model", "description": "Open Codex's model and reasoning effort picker in Herdr"}),
            ]);
        }
    }
    // In particular, do not advertise /resume, /new or /fork: changing the
    // native session identity would detach it from Macro's saved session.
    json!({"sessionUpdate": "available_commands_update", "availableCommands": commands})
}

/// Only standalone native controls may finish on delivery. Ordinary prompts,
/// skills and commands that run the model still require a confirmed turn.
pub(super) fn native_control(kind: TuiAgent, text: &str) -> Option<&str> {
    let text = text.trim();
    if text.contains(['\n', '\r']) {
        return None;
    }
    let mut words = text.split_whitespace();
    let command = words.next()?;
    let argument = words.next();
    let recognized = match kind {
        TuiAgent::Claude => match command {
            "/fast" => matches!(argument, None | Some("on" | "off")),
            "/effort" => matches!(
                argument,
                None | Some("low" | "medium" | "high" | "xhigh" | "max" | "auto" | "status")
            ),
            _ => false,
        },
        TuiAgent::Codex => {
            matches!(command, "/fast" | "/ultrafast" | "/model") && argument.is_none()
        }
    };
    (recognized && words.next().is_none()).then_some(text)
}

#[cfg(test)]
mod test;
