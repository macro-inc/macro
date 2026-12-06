//! What the gateway reads in, and changes about, a client's request body.

use bytes::Bytes;
use serde_json::Value;

use super::models::McpCall;

/// The newest protocol version that still opens with `initialize`.
pub const LATEST_WITH_INITIALIZE: &str = "2025-11-25";
/// The first version without it: there the lifecycle is `server/discover`
/// and per-request metadata.
pub const FIRST_WITHOUT_INITIALIZE: &str = "2026-07-28";

/// An `initialize` that asks for a version without the handshake, asked for
/// [`LATEST_WITH_INITIALIZE`] instead. `None` for every other body. The only
/// change the gateway makes to what a client says: everything else, body and
/// headers, passes as sent but for the inbound adapter's deny lists.
///
/// rmcp 3.9's default client sends exactly this, and a vendor that knows
/// 2026-07-28 refuses it instead of negotiating down (dev, 2026-11-12: Google
/// "Method not supported", Datadog "unsupported protocol version", Zendesk
/// 400 on the header, GitHub ends the session). The spec's answer to a
/// version a server can't open with is the newest one it can, so the gateway
/// asks the vendor for that; the vendor's answer tells the client where the
/// session is.
pub fn negotiable_initialize(body: &[u8]) -> Option<Bytes> {
    let mut value = serde_json::from_slice::<Value>(body).ok()?;
    if value.get("method")?.as_str()? != "initialize" {
        return None;
    }
    let version = value.get_mut("params")?.get_mut("protocolVersion")?;
    // Versions are dates, so they order as text.
    if version.as_str()? < FIRST_WITHOUT_INITIALIZE {
        return None;
    }
    *version = LATEST_WITH_INITIALIZE.into();
    serde_json::to_vec(&value).ok().map(Bytes::from)
}

/// The JSON-RPC method a body calls and, for `tools/call`, its tool, for
/// the proxy span and the connect funnel's first tool call.
pub fn call_of(body: &[u8]) -> McpCall {
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return McpCall::default();
    };
    let Some(method) = value.get("method").and_then(Value::as_str) else {
        return McpCall::default();
    };
    let tool = (method == "tools/call").then(|| {
        value["params"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    });
    McpCall {
        method: Some(method.to_owned()),
        tool,
    }
}

#[cfg(test)]
mod test;
