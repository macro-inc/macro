//! Proxied calls: building a request each mode's vendor answers, calling
//! through `Proxy::call`, and reading the streamed answer.

use bytes::{Bytes, BytesMut};
use connector_core::model::{Body, ConnectTarget, ConnectionId, MacroUserId, Result};
use connector_core::ports::inbound::Proxy;
use connector_core::provider_def::{ApiDef, ProviderDef};
use http_body_util::BodyExt;

use super::World;
use crate::modes::Mode;

/// A proxied response, read to its end.
#[derive(Debug, Clone)]
pub struct Reply {
    /// The provider's status.
    pub status: http::StatusCode,
    /// The response head's headers, as the caller got them.
    pub headers: http::HeaderMap,
    /// The whole body.
    pub body: Bytes,
    /// How many data frames the body arrived in.
    pub frames: usize,
    /// The error the body ended with, if it broke mid-stream.
    pub broke: Option<String>,
}

/// The JSON-RPC request an MCP call sends.
pub const MCP_TOOLS_LIST: &str = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;

/// The `initialize` an MCP client opens a session with.
pub const MCP_INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"testkit","version":"1.0.0"}}}"#;

/// The notification that ends an MCP client's handshake.
pub const MCP_INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

/// The header naming an MCP session.
const MCP_SESSION: &str = "mcp-session-id";

/// An MCP session run through the proxy ([`World::mcp_session`]).
#[derive(Debug, Clone)]
pub struct McpSession {
    /// The session ID the server named on `initialize`, if it keeps sessions.
    pub id: Option<String>,
    /// The `tools/list` answer.
    pub tools: Reply,
    /// The `DELETE` that ended the session, when there was one.
    pub ended: Option<Reply>,
}

impl World {
    /// `Proxy::call`, returning the response with its body still streaming.
    /// The head (or the error) is noted for canary scans.
    pub async fn call_raw(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        let res = self.service.call(user, id, req).await;
        match &res {
            Ok(r) => self.note(
                "response head",
                &format!("{} {:?}", r.status(), r.headers()),
            ),
            Err(e) => self.note("call error", e),
        }
        res
    }

    /// `Proxy::call`, reading the body to its end. The head (or the error)
    /// and the body are noted for canary scans.
    pub async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<Reply> {
        let res = self.call_raw(user, id, req).await?;
        let reply = read(res).await;
        self.note("response body", &String::from_utf8_lossy(&reply.body));
        if let Some(broke) = &reply.broke {
            self.note("response body error", broke);
        }
        Ok(reply)
    }

    /// [`World::call`] with [`api_request`] for `mode`.
    pub async fn call_api(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        mode: &Mode,
    ) -> Result<Reply> {
        self.call(user, id, api_request(mode)).await
    }

    /// An MCP client's session with `mode`'s server through `Proxy::call`,
    /// as the Streamable HTTP transport runs one: `initialize`, then
    /// `notifications/initialized` and `tools/list` carrying the session ID
    /// the server named (if it named one), then a `DELETE` ending that
    /// session. `Err` names the first step that failed.
    pub async fn mcp_session(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        mode: &Mode,
    ) -> std::result::Result<McpSession, String> {
        let path = mcp_path(mode).ok_or_else(|| format!("{} is not MCP", mode.name))?;
        let post = |body: &'static str, session: Option<&str>| {
            let mut req = http::Request::post(path.as_str())
                .header(http::header::CONTENT_TYPE, "application/json")
                .header(http::header::ACCEPT, "application/json, text/event-stream");
            if let Some(s) = session {
                req = req.header(MCP_SESSION, s);
            }
            req.body(Bytes::from_static(body.as_bytes()))
                .map_err(|e| format!("bad MCP request: {e}"))
        };
        let step = |what: &str, r: Result<Reply>, ok: fn(u16) -> bool| match r {
            Ok(reply) if ok(reply.status.as_u16()) => Ok(reply),
            Ok(reply) => Err(format!(
                "MCP {what}: {} {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            )),
            Err(e) => Err(format!("MCP {what}: {e:?}")),
        };
        let success = |s: u16| (200..300).contains(&s);
        let init = step(
            "initialize",
            self.call(user, id, post(MCP_INITIALIZE, None)?).await,
            success,
        )?;
        let session = init
            .headers
            .get(MCP_SESSION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let s = session.as_deref();
        step(
            "notifications/initialized",
            self.call(user, id, post(MCP_INITIALIZED, s)?).await,
            success,
        )?;
        let tools = step(
            "tools/list",
            self.call(user, id, post(MCP_TOOLS_LIST, s)?).await,
            success,
        )?;
        let ended = match s {
            Some(s) => {
                let req = http::Request::delete(path.as_str())
                    .header(MCP_SESSION, s)
                    .body(Bytes::new())
                    .map_err(|e| format!("bad MCP request: {e}"))?;
                Some(step("DELETE", self.call(user, id, req).await, success)?)
            }
            None => None,
        };
        Ok(McpSession {
            id: session,
            tools,
            ended,
        })
    }
}

/// Reads a response to its end, counting frames.
pub async fn read(res: http::Response<Body>) -> Reply {
    let (head, mut body) = res.into_parts();
    let mut buf = BytesMut::new();
    let mut frames = 0;
    let mut broke = None;
    while let Some(frame) = body.frame().await {
        match frame {
            Ok(frame) => {
                if let Ok(data) = frame.into_data() {
                    frames += 1;
                    buf.extend_from_slice(&data);
                }
            }
            Err(e) => {
                broke = Some(e.to_string());
                break;
            }
        }
    }
    Reply {
        status: head.status,
        headers: head.headers,
        body: buf.freeze(),
        frames,
        broke,
    }
}

/// A request `mode`'s vendor answers with 200 for a live connection: the
/// definition's identify request (a path under the API's base URL), or for
/// an MCP provider (named by URL, or in the catalog) a JSON-RPC
/// `tools/list` posted to `/`, which is its MCP endpoint.
pub fn api_request(mode: &Mode) -> http::Request<Bytes> {
    if let Some(path) = mcp_path(mode) {
        return http::Request::post(path)
            .header(http::header::CONTENT_TYPE, "application/json")
            .header(http::header::ACCEPT, "application/json, text/event-stream")
            .body(Bytes::from_static(MCP_TOOLS_LIST.as_bytes()))
            .unwrap_or_else(|e| panic!("bad MCP request: {e}"));
    }
    let (method, path) = identify_request(mode);
    http::Request::builder()
        .method(method)
        .uri(path)
        .header(http::header::ACCEPT, "application/json")
        .body(Bytes::new())
        .unwrap_or_else(|e| panic!("bad request for mode {}: {e}", mode.name))
}

/// The resolved definition of `mode` ([`Mode::resolved`]). Panics for an
/// MCP server named by URL.
pub fn resolved(mode: &Mode) -> &ProviderDef {
    mode.resolved
        .as_ref()
        .unwrap_or_else(|| panic!("mode {} has no definition", mode.name))
}

/// The resolved `api` section of `mode`'s definition. Panics for an MCP
/// server named by URL.
pub fn api_def(mode: &Mode) -> &ApiDef {
    let def = resolved(mode);
    def.api
        .as_ref()
        .unwrap_or_else(|| panic!("{}: no api", def.id.0))
}

/// The method and caller path of `mode`'s identify request
/// (`GET /v1/users/me`), inherited for an alias. Panics for MCP servers
/// named by URL.
pub fn identify_request(mode: &Mode) -> (http::Method, String) {
    let def = resolved(mode);
    let identify = def
        .identify
        .as_ref()
        .unwrap_or_else(|| panic!("{}: no identify", def.id.0));
    let (method, path) = identify
        .request
        .split_once(' ')
        .unwrap_or_else(|| panic!("{}: identify.request is not `METHOD /path`", def.id.0));
    let method = method
        .parse()
        .unwrap_or_else(|e| panic!("{}: bad identify method: {e}", def.id.0));
    (method, path.to_owned())
}

/// Whether `mode` connects an MCP provider: a server named by URL, or a
/// catalog provider with an `mcp_endpoint`.
pub fn is_mcp(mode: &Mode) -> bool {
    matches!(mode.target, ConnectTarget::McpServer(_))
        || mode
            .resolved
            .as_ref()
            .and_then(|d| d.api.as_ref())
            .is_some_and(|a| a.mcp_endpoint.is_some())
}

/// The path a proxied request names to reach `mode`'s MCP endpoint: `/`,
/// for any MCP provider (the proxy maps it to the endpoint). `None` for a
/// REST API.
pub fn mcp_path(mode: &Mode) -> Option<String> {
    is_mcp(mode).then(|| "/".to_owned())
}

/// The URL of `mode`'s MCP endpoint, where a request to `/` goes: the URL a
/// server named by URL was named by, or a catalog provider's `base_url` +
/// `mcp_endpoint` when the base URL has no placeholder. `None` for a REST
/// API.
pub fn mcp_endpoint_url(mode: &Mode) -> Option<url::Url> {
    if let ConnectTarget::McpServer(url) = &mode.target {
        return Some(url.clone());
    }
    let api = mode.resolved.as_ref()?.api.as_ref()?;
    let endpoint = api.mcp_endpoint.as_deref()?;
    if api.base_url.contains('{') {
        return None;
    }
    url::Url::parse(&format!("{}{endpoint}", api.base_url.trim_end_matches('/'))).ok()
}

/// The path of `mode`'s MCP endpoint, where a request to `/` goes, also
/// when the base URL's host has a placeholder (one server per account).
/// `None` for a REST API.
pub fn mcp_endpoint_path(mode: &Mode) -> Option<String> {
    if let ConnectTarget::McpServer(url) = &mode.target {
        return Some(url.path().to_owned());
    }
    let api = mode.resolved.as_ref()?.api.as_ref()?;
    let endpoint = api.mcp_endpoint.as_deref()?;
    let rest = api.base_url.split_once("://")?.1;
    let base_path = rest.find('/').map_or("", |i| &rest[i..]);
    let joined = format!(
        "https://host.example{}{endpoint}",
        base_path.trim_end_matches('/')
    );
    url::Url::parse(&joined).ok().map(|u| u.path().to_owned())
}

/// The host `mode`'s path-only calls go to (its base URL's), when it
/// doesn't depend on the connection (no placeholder).
pub fn fixed_api_host(mode: &Mode) -> Option<String> {
    if let ConnectTarget::McpServer(url) = &mode.target {
        return url.host_str().map(str::to_owned);
    }
    let api = mode.resolved.as_ref()?.api.as_ref()?;
    let host = base_host(&api.base_url)?;
    (!host.contains('{')).then_some(host)
}

/// The host of a base URL template (`{shop}.myshopify.com`), as written.
pub fn base_host(base_url: &str) -> Option<String> {
    let rest = base_url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some(rest[..end].to_owned())
}

/// The path of a base URL template (`/admin/api/2025-10`), without a
/// trailing slash; empty for a bare origin.
pub fn base_path(base_url: &str) -> String {
    let rest = base_url.strip_prefix("https://").unwrap_or(base_url);
    match rest.find('/') {
        Some(i) => rest[i..].trim_end_matches('/').to_owned(),
        None => String::new(),
    }
}

/// The `{name}` placeholders in a template, in order.
pub fn placeholders(template: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        out.push(after[..close].to_owned());
        rest = &after[close + 1..];
    }
    out
}
