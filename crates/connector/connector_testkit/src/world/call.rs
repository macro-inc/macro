//! Proxied calls: building a request each mode's vendor answers, calling
//! through `Proxy::call`, and reading the streamed answer.

use bytes::{Bytes, BytesMut};
use connector_core::model::{Body, ConnectTarget, ConnectionId, MacroUserId, Result};
use connector_core::ports::inbound::Proxy;
use connector_core::provider_def::ConnectDef;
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
/// definition's identify request (a path under the API's base path), or
/// for an MCP server a JSON-RPC `tools/list` posted to the server's path.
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

/// The method and caller path of `mode`'s identify request
/// (`GET /v1/users/me`). Panics for MCP servers named by URL.
pub fn identify_request(mode: &Mode) -> (http::Method, String) {
    let def = mode
        .def
        .as_ref()
        .unwrap_or_else(|| panic!("mode {} has no definition", mode.name));
    let (method, path) = def
        .identify
        .request
        .split_once(' ')
        .unwrap_or_else(|| panic!("{}: identify.request is not `METHOD /path`", def.id.0));
    let method = method
        .parse()
        .unwrap_or_else(|e| panic!("{}: bad identify method: {e}", def.id.0));
    (method, path.to_owned())
}

/// The MCP server's path, if `mode` connects an MCP server (by URL, or a
/// fixed one in the catalog).
pub fn mcp_path(mode: &Mode) -> Option<String> {
    if let ConnectTarget::McpServer(url) = &mode.target {
        return Some(url.path().to_owned());
    }
    match mode.def.as_ref().map(|d| &d.connect) {
        Some(ConnectDef::McpOauth { server_url }) => url::Url::parse(server_url)
            .ok()
            .map(|u| u.path().to_owned()),
        _ => None,
    }
}

/// The host `mode`'s path-only calls go to, when it doesn't depend on the
/// connection (no placeholder).
pub fn fixed_api_host(mode: &Mode) -> Option<String> {
    if let ConnectTarget::McpServer(url) = &mode.target {
        return url.host_str().map(str::to_owned);
    }
    let host = mode.def.as_ref()?.api.hosts.first()?;
    (!host.contains('{')).then(|| host.clone())
}
