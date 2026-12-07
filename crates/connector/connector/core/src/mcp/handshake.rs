//! The MCP lifecycle handshake over Streamable HTTP, as identify runs it to
//! prove a new token: `initialize`, then `notifications/initialized` and a
//! best-effort `DELETE` of the session, both carrying the `Mcp-Session-Id`
//! the server named (a stateful server, such as Pipedrive's, Calendly's or
//! Coda's, answers 400 to anything else without one). A server that takes
//! no `initialize` (one speaking only `server/discover`) is tried with that.
//! A definition's identify tool (`get_me`) is called in the same session,
//! before it ends, and names the account.
//!
//! What a refusal means: 401, and a 403 that isn't for scope, are the token
//! refused; a 403 for `insufficient_scope` is missing scope; 429 is a rate
//! limit; 5xx is the server unavailable.

use bytes::Bytes;
use nom::bytes::complete::tag;
use nom::character::complete::char;
use nom::combinator::{opt, rest};
use nom::sequence::preceded;
use nom::{IResult, Parser};
use serde_json::Value;

use super::account::{Named, scalar};
use super::challenge::bearer;
use super::discovery::discover_request;
use crate::model::{Error, Result};
use crate::provider::Upstream;

/// The session header of the Streamable HTTP transport.
pub(crate) const SESSION_HEADER: &str = "mcp-session-id";
/// The header naming the negotiated revision on requests after `initialize`.
const VERSION_HEADER: &str = "mcp-protocol-version";
/// The revision `initialize` offers: the latest with the `initialize`
/// handshake. A server answers with the one it speaks.
pub(crate) const INITIALIZE_VERSION: &str = "2025-11-25";
/// How the service names itself to a server.
const CLIENT_NAME: &str = "macro-connector";
const CLIENT_VERSION: &str = "1.0.0";
const JSON: &str = "application/json";
const ACCEPT: &str = "application/json, text/event-stream";
/// Seconds a 429 without `Retry-After` waits.
pub(crate) const DEFAULT_RETRY_AFTER_SECS: u64 = 60;
const INSUFFICIENT_SCOPE: &str = "insufficient_scope";

/// What a successful `initialize` told the client.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Initialized {
    /// The session the server opened, if it keeps sessions.
    pub(crate) session: Option<String>,
    /// The revision the server answered with, if it said.
    pub(crate) version: Option<String>,
}

/// A definition's identify tool: the call, and JSON pointers into its
/// result's data for the account ID and label.
#[derive(Clone, Debug)]
pub(crate) struct IdentifyTool {
    pub(crate) name: String,
    pub(crate) arguments: serde_json::Map<String, Value>,
    pub(crate) account_id: String,
    pub(crate) label: String,
}

/// Proves the upstream's token with the handshake at `/` (the server), and
/// asks `tool`, if any, who consented. `Ok` once the server accepts
/// `initialize` (or, failing that, `server/discover`), with the account the
/// tool named (`None` without a tool, or when it didn't answer readably);
/// the session is closed again before returning.
pub(crate) async fn prove_token(
    upstream: &dyn Upstream,
    tool: Option<&IdentifyTool>,
) -> Result<Option<Named>> {
    let res = upstream.send(initialize_request("/")?).await?;
    let status = res.status().as_u16();
    if (200..300).contains(&status) {
        let init = initialized(&res);
        notify(upstream, &init).await;
        let named = match tool {
            Some(tool) => call_tool(upstream, &init, tool).await,
            None => None,
        };
        end(upstream, &init).await;
        return Ok(named);
    }
    if matches!(status, 401 | 403 | 429 | 500..=599) {
        return Err(refusal(&res));
    }
    // A server that takes no `initialize` (or not this way): the newer
    // stateless probe, which it may take instead.
    tracing::info!(status, "connector.mcp_initialize_refused");
    let res = upstream.send(discover_request("/")?).await?;
    if !res.status().is_success() {
        return Err(refusal(&res));
    }
    let stateless = Initialized {
        session: None,
        version: None,
    };
    Ok(match tool {
        Some(tool) => call_tool(upstream, &stateless, tool).await,
        None => None,
    })
}

/// Calls the identify tool in the session `init` names and reads the
/// account from its answer. `None` (logged by kind) when the call fails or
/// the answer doesn't carry the account ID.
async fn call_tool(
    upstream: &dyn Upstream,
    init: &Initialized,
    tool: &IdentifyTool,
) -> Option<Named> {
    let failed = |why: &'static str| {
        tracing::info!(tool = %tool.name, why, "connector.mcp_identify_tool_failed");
        None
    };
    let Ok(req) = tool_request("/", init, tool) else {
        return failed("request");
    };
    let res = match upstream.send(req).await {
        Ok(res) if res.status().is_success() => res,
        Ok(_) => return failed("status"),
        Err(_) => return failed("transport"),
    };
    let Some(result) = rpc_answer(res.body()).and_then(|v| v.get("result").cloned()) else {
        return failed("no_result");
    };
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        return failed("tool_error");
    }
    let Some(data) = tool_data(&result) else {
        return failed("no_data");
    };
    let Some(id) = data.pointer(&tool.account_id).and_then(scalar) else {
        return failed("no_account_id");
    };
    let label = data
        .pointer(&tool.label)
        .and_then(scalar)
        .unwrap_or_else(|| id.clone());
    Some(Named { id, label })
}

/// A tool result's data: `structuredContent`, else its first text content
/// that is JSON.
fn tool_data(result: &Value) -> Option<Value> {
    if let Some(structured) = result.get("structuredContent").filter(|v| v.is_object()) {
        return Some(structured.clone());
    }
    result
        .get("content")?
        .as_array()?
        .iter()
        .filter(|c| c.get("type").and_then(Value::as_str) == Some("text"))
        .find_map(|c| serde_json::from_str::<Value>(c.get("text")?.as_str()?).ok())
}

/// `tools/call` for `tool`, in the session `init` names.
fn tool_request(
    uri: &str,
    init: &Initialized,
    tool: &IdentifyTool,
) -> Result<http::Request<Bytes>> {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": tool.name, "arguments": tool.arguments },
    });
    let req = http::Request::post(uri)
        .header(http::header::CONTENT_TYPE, JSON)
        .header(http::header::ACCEPT, ACCEPT);
    with_session(req, init.session.as_deref(), init.version.as_deref())
        .body(Bytes::from(body.to_string()))
        .map_err(|_| Error::Invalid(format!("bad MCP server URL {uri}")))
}

/// `notifications/initialized`. Best effort: the token is already proven,
/// so a failure here is only logged.
async fn notify(upstream: &dyn Upstream, init: &Initialized) {
    let notified = match initialized_request("/", init) {
        Ok(req) => upstream.send(req).await.map(|r| r.status().as_u16()),
        Err(e) => Err(e),
    };
    if let Ok(status) = &notified
        && !(200..300).contains(status)
    {
        tracing::info!(status, "connector.mcp_initialized_refused");
    }
}

/// `DELETE` of the session, when the server opened one. Best effort.
async fn end(upstream: &dyn Upstream, init: &Initialized) {
    let Some(session) = &init.session else {
        return;
    };
    let ended = match end_request("/", session, init.version.as_deref()) {
        Ok(req) => upstream.send(req).await.map(|r| r.status().as_u16()),
        Err(e) => Err(e),
    };
    if let Ok(status) = ended
        && !(200..300).contains(&status)
        && status != 405
    {
        tracing::info!(status, "connector.mcp_session_end_refused");
    }
}

/// The error a refused handshake request means.
pub(crate) fn refusal(res: &http::Response<Bytes>) -> Error {
    let status = res.status().as_u16();
    match status {
        403 => match bearer(res.headers()) {
            Some(c) if c.param("error") == Some(INSUFFICIENT_SCOPE) => {
                Error::MissingScope { needed: c.scopes() }
            }
            _ => Error::Invalid(format!("the MCP server rejected the new token ({status})")),
        },
        429 => Error::RateLimited {
            retry_after_secs: retry_after(res.headers()),
        },
        500..=599 => Error::Unavailable,
        401 => Error::Invalid(format!("the MCP server rejected the new token ({status})")),
        _ => Error::Invalid(format!(
            "the MCP server refused the MCP handshake ({status})"
        )),
    }
}

/// `Retry-After` in seconds, else the default.
pub(crate) fn retry_after(headers: &http::HeaderMap) -> u64 {
    headers
        .get(http::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok()?.trim().parse().ok())
        .unwrap_or(DEFAULT_RETRY_AFTER_SECS)
}

/// The `initialize` request, without a session or revision header (both
/// come from its answer).
pub(crate) fn initialize_request(uri: &str) -> Result<http::Request<Bytes>> {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": INITIALIZE_VERSION,
            "capabilities": {},
            "clientInfo": { "name": CLIENT_NAME, "version": CLIENT_VERSION },
        },
    });
    http::Request::post(uri)
        .header(http::header::CONTENT_TYPE, JSON)
        .header(http::header::ACCEPT, ACCEPT)
        .body(Bytes::from(body.to_string()))
        .map_err(|_| Error::Invalid(format!("bad MCP server URL {uri}")))
}

/// `notifications/initialized` in the session `init` names.
fn initialized_request(uri: &str, init: &Initialized) -> Result<http::Request<Bytes>> {
    let body = serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let req = http::Request::post(uri)
        .header(http::header::CONTENT_TYPE, JSON)
        .header(http::header::ACCEPT, ACCEPT);
    with_session(req, init.session.as_deref(), init.version.as_deref())
        .body(Bytes::from(body.to_string()))
        .map_err(|_| Error::Invalid(format!("bad MCP server URL {uri}")))
}

/// The `DELETE` that ends `session`.
fn end_request(uri: &str, session: &str, version: Option<&str>) -> Result<http::Request<Bytes>> {
    with_session(http::Request::delete(uri), Some(session), version)
        .body(Bytes::new())
        .map_err(|_| Error::Invalid(format!("bad MCP server URL {uri}")))
}

fn with_session(
    mut req: http::request::Builder,
    session: Option<&str>,
    version: Option<&str>,
) -> http::request::Builder {
    if let Some(s) = session {
        req = req.header(SESSION_HEADER, s);
    }
    if let Some(v) = version {
        req = req.header(VERSION_HEADER, v);
    }
    req
}

/// The session and revision a successful `initialize` answer names: the
/// session from its header, the revision from the JSON-RPC result, in a
/// JSON body or an SSE event.
pub(crate) fn initialized(res: &http::Response<Bytes>) -> Initialized {
    let session = res
        .headers()
        .get(SESSION_HEADER)
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let version = rpc_answer(res.body())
        .and_then(|v| {
            v.pointer("/result/protocolVersion")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        // A revision header must be a header value.
        .filter(|v| http::HeaderValue::from_str(v).is_ok());
    Initialized { session, version }
}

/// The JSON-RPC answer in `body`: the body itself as JSON, else the first
/// SSE event whose data is a JSON-RPC answer (with `result` or `error`).
fn rpc_answer(body: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(body).ok()?;
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        return Some(v);
    }
    let mut data = String::new();
    for line in text.lines().chain(std::iter::once("")) {
        if line.is_empty() {
            // The end of an event.
            if let Ok(v) = serde_json::from_str::<Value>(&data)
                && (v.get("result").is_some() || v.get("error").is_some())
            {
                return Some(v);
            }
            data.clear();
        } else if let Ok((_, value)) = data_field(line) {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(value);
        }
    }
    None
}

/// An SSE `data` field line's value (one optional space after the colon).
fn data_field(line: &str) -> IResult<&str, &str> {
    preceded((tag("data:"), opt(char(' '))), rest).parse(line)
}

#[cfg(test)]
mod test;
