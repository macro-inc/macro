//! Each MCP exchange the proxy forwards through a connection is recorded
//! once, with who served it, through the connectors' audit sink.

use crate::model::{McpCaller, McpDestination, UpstreamCall};
use integrations_core::models::ConnectorId;
use integrations_core::served::{Actor, AuditSink, CallScope, CallStatus, Endpoint, OwnerRef};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use std::time::Instant;

/// One exchange on its way: what its record holds before the upstream
/// answers.
pub(super) struct AuditedExchange {
    sink: Arc<dyn AuditSink>,
    by: integrations_core::served::ServedBy,
    scope: CallScope,
    method: String,
    tool: String,
    started: Instant,
}

impl AuditedExchange {
    /// An exchange through `upstream` with `owner`'s connection, made by
    /// `caller`: the MCP `method` (or the HTTP method where the body was
    /// not read) and the tool a `tools/call` names. `None` without a sink,
    /// or for an upstream no connection backs.
    pub(super) fn start(
        sink: Option<&Arc<dyn AuditSink>>,
        upstream: &UpstreamCall,
        caller: McpCaller,
        owner: &MacroUserIdStr<'static>,
        destination: &McpDestination,
        method: &str,
        tool: &str,
    ) -> Option<Self> {
        let sink = Arc::clone(sink?);
        let by = upstream.server()?.clone();
        Some(Self {
            sink,
            by,
            scope: CallScope {
                owner: OwnerRef::of(owner),
                actor: actor(caller),
                integration: match destination {
                    McpDestination::Connected(slug) => ConnectorId::parse(slug.as_str()).ok(),
                    _ => None,
                },
                endpoint: Endpoint::Mcp,
            },
            method: method.to_owned(),
            tool: tool.to_owned(),
            started: Instant::now(),
        })
    }

    /// Record how it ended.
    pub(super) fn finish(self, status: CallStatus) {
        self.sink.record(self.scope.served(
            self.by,
            self.method,
            self.tool,
            status,
            self.started.elapsed(),
        ));
    }
}

/// Who made an exchange: the agent session, or the account itself.
fn actor(caller: McpCaller) -> Actor {
    match caller {
        McpCaller::Session { session, .. } => Actor::AgentSession(session.to_string()),
        McpCaller::Account => Actor::User,
    }
}

/// The MCP method a request body names, and the tool a `tools/call` names
/// (empty for any other method); `None` for a body that is not a JSON-RPC
/// request.
pub(super) fn rpc_of(body: &[u8]) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    rpc_of_value(&value)
}

/// [`rpc_of`] for a request already parsed.
pub(super) fn rpc_of_value(value: &serde_json::Value) -> Option<(String, String)> {
    let method = value.get("method")?.as_str()?.to_owned();
    let tool = value["params"]["name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    Some((method, tool))
}

/// How a forwarded exchange ended: the upstream's status, or failed when
/// no answer came back.
pub(super) fn exchange_status(
    sent: &Result<crate::model::ProxyResponse, crate::error::EgressError>,
) -> CallStatus {
    match sent {
        Ok(response) => CallStatus::Http(response.status().as_u16()),
        Err(_) => CallStatus::Failed,
    }
}
