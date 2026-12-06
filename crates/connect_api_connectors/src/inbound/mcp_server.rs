//! Connect's own MCP server for API connectors: apps whose MCP Connect serves
//! itself over the vendor's regular API, labelled `connector = "api"` in the
//! catalog. Stateless JSON over POST, which is all the tools need. The
//! JSON-RPC here; what each tool does is the domain's.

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
    domain::{
        VendorApis,
        service::{ApiConnectorsService, CallOutcome},
        slack,
        slack_home::SlackHomes,
    },
    outbound::{
        autodesk::AutodeskApi, google_drive::GoogleDriveApi, google_rest::GoogleApis,
        highlevel::HighLevelApi, slack::SlackApi,
    },
};
use connect_core::domain::ports::Grants;
use connect_gateway::inbound::{ApiConnectors, domain_error, error};

/// Base64 of the largest upload `create_file` or `update_file` takes, plus the
/// rest of the call.
const MAX_REQUEST_BYTES: usize = 8 * 1024 * 1024;
const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// Connect's own MCP servers, as the gateway reaches them: one
/// [`ApiConnectorsService`] over each vendor's REST client.
#[derive(Clone)]
pub struct ApiConnectorsState {
    service: Arc<ApiConnectorsService>,
}

impl ApiConnectorsState {
    /// Over each vendor's REST client, the users' grants and, where the
    /// service runs with them, Slack Homes.
    pub fn new(
        google_drive: GoogleDriveApi,
        google_apis: GoogleApis,
        slack: SlackApi,
        autodesk: AutodeskApi,
        highlevel: HighLevelApi,
        grants: Arc<dyn Grants>,
        homes: Option<SlackHomes>,
    ) -> Self {
        let vendors = VendorApis {
            drive: Arc::new(google_drive),
            tasks: Arc::new(google_apis.tasks),
            meet: Arc::new(google_apis.meet),
            forms: Arc::new(google_apis.forms),
            forms_drive: Arc::new(google_apis.drive),
            youtube: Arc::new(google_apis.youtube),
            youtube_analytics: Arc::new(google_apis.youtube_analytics),
            slack: Arc::new(slack),
            autodesk: Arc::new(autodesk),
            highlevel: Arc::new(highlevel),
        };
        Self {
            service: Arc::new(ApiConnectorsService::new(vendors, grants, homes)),
        }
    }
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
        serve(&self.service, customer_id, user_id, app_id, request).await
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
    service: &ApiConnectorsService,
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
    let method = message["method"].as_str().unwrap_or_default();
    tracing::Span::current().record("method", method);
    let session = match service.open(customer_id, user_id, app_id).await {
        Ok(session) => session,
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
                    "serverInfo": service.server_info(&session),
                }),
            )
        }
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({"tools": service.tools(&session)})),
        "tools/call" => {
            let name = message["params"]["name"].as_str().unwrap_or_default();
            let arguments = &message["params"]["arguments"];
            match service
                .call_tool(customer_id, user_id, app_id, session, name, arguments)
                .await
            {
                CallOutcome::UnknownTool => rpc_error(StatusCode::OK, id, -32602, "Unknown tool"),
                CallOutcome::Tool(outcome) => rpc_result(id, tool_result(outcome)),
                CallOutcome::Failed(error_value) => domain_error(error_value, app_id),
            }
        }
        _ => rpc_error(StatusCode::OK, id, -32601, "Method not found"),
    }
}
