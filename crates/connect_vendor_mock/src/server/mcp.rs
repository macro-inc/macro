//! The vendor's MCP endpoint (streamable HTTP: JSON-RPC over POST, JSON
//! responses), and the bearer and rate-limit rules it shares with the API.

use std::time::Duration;

use axum::{http::header, response::Response};
use serde_json::{Value, json};

use super::{
    Fault,
    http::{self, Incoming},
    state::{State, Window, to_json},
};
use crate::profile::ChallengeOn;

/// The revision the mock speaks when a client asks for one it doesn't know.
const PROTOCOL_VERSION: &str = "2025-06-18";
const KNOWN_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// The `Authorization` header of an API request, checked.
pub(crate) enum Bearer {
    Missing,
    /// Unknown, expired, or revoked.
    Rejected,
    Valid(String),
}

impl State {
    pub fn bare_mcp(&mut self, request: &Incoming) -> Response {
        match self.bearer(request) {
            Bearer::Valid(_) => http::body(
                403,
                "text/plain; charset=utf-8",
                "No Headless agent identity found in the verified access token",
            ),
            Bearer::Missing => self.challenge(),
            Bearer::Rejected => self.expired_token(),
        }
    }

    pub fn bearer(&mut self, request: &Incoming) -> Bearer {
        let Some(token) = request.bearer() else {
            return Bearer::Missing;
        };
        self.revoke_all_if_armed();
        if self.access_token_works(token) {
            Bearer::Valid(token.to_owned())
        } else {
            Bearer::Rejected
        }
    }

    /// What a request with an expired or revoked access token gets.
    pub fn expired_token(&self) -> Response {
        let expired = &self.profile.api.expired_token;
        let mut response = match &expired.body {
            Some(body) => http::recorded(expired.status, &to_json(body)),
            None => http::empty(expired.status),
        };
        if let Some(challenge) = &expired.www_authenticate {
            http::set_header(
                &mut response,
                header::WWW_AUTHENTICATE,
                &self.site.rewrite(challenge),
            );
        }
        response
    }

    /// Counts one request against `token`'s window. `Some` is the vendor's
    /// rate-limit response.
    pub fn rate_limit(&mut self, token: &str) -> Option<Response> {
        let now = self.now;
        let forced = self
            .take_fault(|fault| *fault == Fault::RateLimitNow)
            .is_some();
        let Some(limit) = &self.profile.api.rate_limit else {
            return forced.then(|| {
                self.recorded.rate_limited += 1;
                http::empty(429)
            });
        };
        let length = Duration::from_secs(limit.window_seconds);
        let window = self.windows.entry(token.to_owned()).or_insert(Window {
            started: now,
            requests: 0,
        });
        if now - window.started >= length {
            *window = Window {
                started: now,
                requests: 0,
            };
        }
        if !forced && (!self.rate_limited || window.requests < limit.requests) {
            window.requests += 1;
            return None;
        }

        // Whole seconds, rounded up: a client that waits this long is let in.
        let left = (window.started + length - now).as_secs_f64().ceil() as u64;
        let mut response = match &limit.body {
            Some(body) => http::recorded(limit.status, &to_json(body)),
            None => http::empty(limit.status),
        };
        for (name, value) in &limit.headers {
            if let Ok(name) = header::HeaderName::from_bytes(name.as_bytes()) {
                let value = value.replace("{seconds}", &left.to_string());
                http::set_header(&mut response, name, &value);
            }
        }
        self.recorded.rate_limited += 1;
        Some(response)
    }

    pub fn mcp(&mut self, request: &Incoming) -> Response {
        let challenge_on = self.profile.discovery.challenge_on;
        let token = match self.bearer(request) {
            Bearer::Rejected => return self.expired_token(),
            Bearer::Missing if challenge_on == ChallengeOn::Initialize => {
                return self.challenge();
            }
            Bearer::Missing => None,
            Bearer::Valid(token) => Some(token),
        };
        if request.method != "POST" {
            // No server-initiated stream and no sessions to end. A client
            // probing for a challenge with GET finds none here either.
            return http::method_not_allowed("POST");
        }
        let message: Value = match serde_json::from_slice(&request.body) {
            Ok(message) => message,
            Err(_) => return rpc_error(400, &Value::Null, PARSE_ERROR, "Parse error"),
        };
        let Some(method) = message["method"].as_str() else {
            return rpc_error(400, &message["id"], INVALID_REQUEST, "Invalid request");
        };
        match &token {
            Some(token) => {
                if let Some(limited) = self.rate_limit(token) {
                    return limited;
                }
                self.recorded.api_calls += 1;
            }
            // Google's servers answer everything but a tool call without a
            // token. The recorded challenge is empty, so the mock answers as
            // it does for a token that no longer works.
            None if method == "tools/call" => return self.expired_token(),
            None => {}
        }

        let Some(id) = message.get("id").filter(|id| !id.is_null()) else {
            // A notification: accepted, never answered.
            return http::empty(202);
        };
        let params = &message["params"];
        let result = match method {
            "initialize" => Ok(self.initialize(params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => self.call_tool(params),
            _ => Err((METHOD_NOT_FOUND, "Method not found")),
        };
        match result {
            Ok(result) => http::json(200, &json!({"jsonrpc": "2.0", "id": id, "result": result})),
            Err((code, message)) => rpc_error(200, id, code, message),
        }
    }

    /// The recorded answer to a request with no token.
    fn challenge(&self) -> Response {
        let mut response = http::empty(401);
        if let Some(challenge) = &self.site.challenge {
            http::set_header(&mut response, header::WWW_AUTHENTICATE, challenge);
        }
        response
    }

    fn initialize(&self, params: &Value) -> Value {
        let requested = params["protocolVersion"].as_str().unwrap_or_default();
        let version = if KNOWN_PROTOCOL_VERSIONS.contains(&requested) {
            requested
        } else {
            PROTOCOL_VERSION
        };
        json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {
                "name": format!("mock-{}", self.profile.app),
                "version": env!("CARGO_PKG_VERSION"),
            },
        })
    }

    fn call_tool(&self, params: &Value) -> Result<Value, (i64, &'static str)> {
        let app = &self.profile.app;
        let argument = |name: &str| params["arguments"][name].as_str().unwrap_or_default();
        let text = match params["name"].as_str() {
            Some("mock_search") => format!(
                "Mock {app} records matching {:?}: mock-record-1, mock-record-2",
                argument("query")
            ),
            Some("mock_get_record") => {
                format!("Mock {app} record {:?}: synthetic content", argument("id"))
            }
            _ => return Err((INVALID_PARAMS, "Unknown tool")),
        };
        Ok(json!({"content": [{"type": "text", "text": text}], "isError": false}))
    }
}

/// Two read-only tools over synthetic records.
fn tools() -> Value {
    let tool = |name: &str, title: &str, description: &str, argument: &str| {
        json!({
            "name": name,
            "title": title,
            "description": description,
            "inputSchema": {
                "type": "object",
                "properties": {argument: {"type": "string"}},
                "required": [argument],
            },
            "annotations": {"readOnlyHint": true},
        })
    };
    json!([
        tool(
            "mock_search",
            "Search records",
            "Searches the mock vendor's synthetic records.",
            "query"
        ),
        tool(
            "mock_get_record",
            "Get a record",
            "Reads one of the mock vendor's synthetic records.",
            "id"
        ),
    ])
}

fn rpc_error(status: u16, id: &Value, code: i64, message: &str) -> Response {
    http::json(
        status,
        &json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
    )
}
