//! Native command discovery and completion at the ACP boundary. Herdr does
//! not expose a command catalog, so advertise the adapter's built-ins.

use agent_client_protocol::JsonRpcMessage as _;
use agent_client_protocol::schema::v1::{
    LoadSessionRequest, NewSessionRequest, RequestId, SessionId,
};
use macrod_core::adapter::{HarnessAdapter, SlashCommandSpec};

use super::{Adapter, Arc, Value, json};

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
            self.notify_update(&session.0, available(self.adapter()));
            // After the load's response, so Macro has the session open.
            if LoadSessionRequest::matches_method(method)
                && let Ok(loaded) = self.session(&session)
            {
                self.report_credential(&loaded);
            }
        }
    }
}

fn available(adapter: &dyn HarnessAdapter) -> Value {
    let commands: Vec<Value> = adapter
        .available_commands()
        .into_iter()
        .map(encode_command_spec)
        .collect();
    json!({"sessionUpdate": "available_commands_update", "availableCommands": commands})
}

fn encode_command_spec(spec: SlashCommandSpec) -> Value {
    match spec.input_hint {
        Some(hint) => json!({
            "name": spec.name,
            "description": spec.description,
            "input": {"hint": hint},
        }),
        None => json!({
            "name": spec.name,
            "description": spec.description,
        }),
    }
}

/// Only standalone native controls may finish on delivery. Ordinary prompts,
/// skills and commands that run the model still require a confirmed turn.
pub(super) fn native_control<'a>(adapter: &dyn HarnessAdapter, text: &'a str) -> Option<&'a str> {
    let trimmed = text.trim();
    adapter
        .is_native_control_command(trimmed)
        .then_some(trimmed)
}

#[cfg(test)]
mod test;
