//! Connect's own MCP server for API connectors: apps whose MCP Connect serves
//! itself over the vendor's regular API, labelled `connector = "api"` in the
//! catalog. Stateless JSON over POST, which is all the tools need.

use std::sync::Arc;

use axum::{
    Json,
    body::to_bytes,
    extract::Request,
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    outbound::{
        autodesk::AutodeskApi,
        google_drive::{DriveError, GoogleDriveApi},
        google_rest::GoogleApis,
        highlevel::HighLevelApi,
        slack::SlackApi,
    },
    slack_home::SlackHomes,
};
use connect_core::domain::{Grant, ports::Grants};
use connect_gateway::inbound::{ApiConnectors, domain_error, error};

mod autodesk;
mod google_drive;
mod google_forms;
mod google_meet;
mod google_tasks;
mod highlevel;
mod slack;
mod youtube;

/// What Connect's own MCP servers need: each vendor's REST client, and the
/// users' grants.
#[derive(Clone)]
pub struct ApiConnectorsState {
    pub google_drive: GoogleDriveApi,
    pub google_apis: GoogleApis,
    pub slack: SlackApi,
    pub autodesk: AutodeskApi,
    pub highlevel: HighLevelApi,
    pub grants: Arc<dyn Grants>,
}

#[async_trait::async_trait]
impl ApiConnectors for ApiConnectorsState {
    async fn serve(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        request: Request,
    ) -> Response {
        serve(self, customer_id, user_id, app_id, request).await
    }
}

/// Base64 of the largest upload `create_file` or `update_file` takes, plus the
/// rest of the call.
const MAX_REQUEST_BYTES: usize = 8 * 1024 * 1024;
const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// What a tool call came to, short of a stale token.
#[derive(Debug)]
pub(super) enum ToolError {
    /// The call was refused before reaching the vendor, or the vendor said no.
    Failed(String),
    /// Refresh the token and call again.
    Unauthorized,
}

/// A vendor that failed rather than refused may answer a moment later: its
/// text says so. A refusal reads as the vendor put it.
impl From<DriveError> for ToolError {
    fn from(value: DriveError) -> Self {
        let transient = value.failure().is_transient();
        let text = match value {
            DriveError::Unauthorized => return Self::Unauthorized,
            DriveError::Api {
                service,
                status,
                message,
            } => format!("{service} returned {status}: {message}"),
            DriveError::Transport { service, .. } => format!("Couldn't reach the {service}"),
        };
        if transient && !text.contains("try again") {
            Self::Failed(format!("{text}; try again"))
        } else {
            Self::Failed(text)
        }
    }
}

/// The API connectors this server answers for, by app id.
#[derive(Clone, Copy)]
enum Connector {
    Drive,
    Tasks,
    Meet,
    Forms,
    Youtube,
    Slack,
    Autodesk,
    HighLevel,
}

impl Connector {
    fn of(app_id: &str) -> Option<Self> {
        match app_id {
            "google_drive" => Some(Self::Drive),
            "google_tasks" => Some(Self::Tasks),
            "google_meet" => Some(Self::Meet),
            "google_forms" => Some(Self::Forms),
            "youtube" => Some(Self::Youtube),
            "slack" => Some(Self::Slack),
            "autodesk" => Some(Self::Autodesk),
            "highlevel" => Some(Self::HighLevel),
            _ => None,
        }
    }

    fn server_info(self) -> Value {
        let (name, title) = match self {
            Self::Drive => (
                "macro-connect-google-drive",
                "Google Drive, by Macro Connect over Google's Drive and Docs APIs",
            ),
            Self::Tasks => (
                "macro-connect-google-tasks",
                "Google Tasks, by Macro Connect over Google's Tasks API",
            ),
            Self::Meet => (
                "macro-connect-google-meet",
                "Google Meet, by Macro Connect over Google's Meet REST API",
            ),
            Self::Forms => (
                "macro-connect-google-forms",
                "Google Forms, by Macro Connect over Google's Forms API",
            ),
            Self::Youtube => (
                "macro-connect-youtube",
                "YouTube, by Macro Connect over Google's YouTube Data and Analytics APIs",
            ),
            Self::Slack => (
                "macro-connect-slack",
                "Slack, by Macro Connect over Slack's Web API",
            ),
            Self::Autodesk => (
                "macro-connect-autodesk",
                "Autodesk, by Macro Connect over Autodesk Platform Services' Data Management and OSS APIs",
            ),
            Self::HighLevel => (
                "macro-connect-highlevel",
                "HighLevel, by Macro Connect over HighLevel's REST API",
            ),
        };
        json!({"name": name, "title": title, "version": env!("CARGO_PKG_VERSION")})
    }

    fn tools(self) -> Vec<Value> {
        match self {
            Self::Drive => google_drive::tools(),
            Self::Tasks => google_tasks::tools(),
            Self::Meet => google_meet::tools(),
            Self::Forms => google_forms::tools(),
            Self::Youtube => youtube::tools(),
            Self::Slack => slack::tools(),
            Self::Autodesk => autodesk::tools(),
            Self::HighLevel => highlevel::tools(),
        }
    }

    fn has_tool(self, name: &str) -> bool {
        match self {
            Self::Drive => google_drive::has_tool(name),
            Self::Tasks => google_tasks::has_tool(name),
            Self::Meet => google_meet::has_tool(name),
            Self::Forms => google_forms::has_tool(name),
            Self::Youtube => youtube::has_tool(name),
            Self::Slack => slack::has_tool(name),
            Self::Autodesk => autodesk::has_tool(name),
            Self::HighLevel => highlevel::has_tool(name),
        }
    }

    async fn call(
        self,
        state: &ApiConnectorsState,
        grant: &Grant,
        name: &str,
        arguments: &Value,
    ) -> Result<Value, ToolError> {
        let token = grant.access_token.as_str();
        match self {
            Self::Drive => google_drive::call(&state.google_drive, token, name, arguments).await,
            Self::Tasks => {
                google_tasks::call(&state.google_apis.tasks, token, name, arguments).await
            }
            Self::Meet => google_meet::call(&state.google_apis.meet, token, name, arguments).await,
            Self::Forms => {
                let apis = &state.google_apis;
                google_forms::call(&apis.forms, &apis.drive, token, name, arguments).await
            }
            Self::Youtube => {
                let apis = &state.google_apis;
                youtube::call(
                    &apis.youtube,
                    &apis.youtube_analytics,
                    token,
                    name,
                    arguments,
                )
                .await
            }
            Self::Slack => slack::call(&state.slack, token, &grant.scopes, name, arguments).await,
            Self::Autodesk => autodesk::call(&state.autodesk, token, name, arguments).await,
            Self::HighLevel => highlevel::call(&state.highlevel, token, name, arguments).await,
        }
    }
}

/// A Slack tool's title, for the user's App Home.
pub fn slack_tool_title(name: &str) -> Option<String> {
    slack::title(name)
}

fn rpc_result(id: &Value, result: Value) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

fn rpc_error(status: StatusCode, id: &Value, code: i32, message: &str) -> Response {
    (
        status,
        Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})),
    )
        .into_response()
}

fn tool_result(outcome: Result<Value, String>) -> Value {
    match outcome {
        Ok(value) => json!({
            "content": [{"type": "text", "text": value.to_string()}],
            "structuredContent": value,
            "isError": false,
        }),
        Err(message) => json!({
            "content": [{"type": "text", "text": message}],
            "isError": true,
        }),
    }
}

async fn serve(
    state: &ApiConnectorsState,
    customer_id: Uuid,
    user_id: &str,
    app_id: &str,
    request: Request,
) -> Response {
    if request.method() != Method::POST {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "POST")],
            "This MCP server is stateless JSON over POST.",
        )
            .into_response();
    }
    // Present where the service runs with Slack Homes (see `main::run`).
    let homes = request.extensions().get::<SlackHomes>().cloned();
    let Ok(body) = to_bytes(request.into_body(), MAX_REQUEST_BYTES).await else {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "invalid_body", app_id);
    };
    let Ok(message) = serde_json::from_slice::<Value>(&body) else {
        return rpc_error(
            StatusCode::BAD_REQUEST,
            &Value::Null,
            -32700,
            "Not JSON-RPC JSON",
        );
    };
    let Some(connector) = Connector::of(app_id) else {
        return error(StatusCode::NOT_FOUND, "not_found", app_id);
    };
    let method = message["method"].as_str().unwrap_or_default();
    tracing::Span::current().record("method", method);
    let mut grant = match state.grants.export(customer_id, user_id, app_id).await {
        Ok(grant) => grant,
        Err(error_value) => return domain_error(error_value, app_id),
    };
    // A notification or a client's response: nothing to answer.
    let Some(id) = message.get("id") else {
        return StatusCode::ACCEPTED.into_response();
    };
    match method {
        "initialize" => {
            let requested = message["params"]["protocolVersion"]
                .as_str()
                .unwrap_or_default();
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|version| **version == requested)
                .unwrap_or(&PROTOCOL_VERSIONS[0]);
            rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": connector.server_info(),
                }),
            )
        }
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({"tools": connector.tools()})),
        "tools/call" => {
            let name = message["params"]["name"].as_str().unwrap_or_default();
            if !connector.has_tool(name) {
                return rpc_error(StatusCode::OK, id, -32602, "Unknown tool");
            }
            let arguments = &message["params"]["arguments"];
            let mut retried = false;
            let (response, ok) = loop {
                let outcome = connector.call(state, &grant, name, arguments).await;
                match outcome {
                    Ok(value) => break (rpc_result(id, tool_result(Ok(value))), true),
                    Err(ToolError::Failed(text)) => {
                        break (rpc_result(id, tool_result(Err(text))), false);
                    }
                    Err(ToolError::Unauthorized) => {}
                }
                match state
                    .grants
                    .recover_vendor_unauthorized(
                        customer_id,
                        user_id,
                        app_id,
                        &grant.access_token,
                        true,
                        retried,
                    )
                    .await
                {
                    Ok(Some(next)) => {
                        grant = next;
                        retried = true;
                    }
                    Ok(None) => {
                        break (
                            domain_error(connect_core::domain::Error::NeedsReauth, app_id),
                            false,
                        );
                    }
                    Err(error_value) => break (domain_error(error_value, app_id), false),
                }
            };
            if let Some(homes) = &homes {
                homes.record_call(customer_id, user_id, app_id, name, ok);
            }
            state
                .grants
                .record_tool_call(customer_id, user_id, app_id, name, ok)
                .await;
            response
        }
        _ => rpc_error(StatusCode::OK, id, -32601, "Method not found"),
    }
}

#[cfg(test)]
mod test;
