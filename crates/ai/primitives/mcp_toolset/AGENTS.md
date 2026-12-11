# mcp_toolset

An `ai_toolset::ToolSet` adapter over already-connected MCP server sessions:
lists their tools, mangles names (`mcp__<server>__<tool>`) and routes calls
back. `CombinedToolSet` joins static and MCP tools for chat and the in-process
runtime. Opening and authenticating sessions belongs to the integration
sources; `signed` is the one transport piece here: `SignedHttpClient`, an rmcp
HTTP client whose every request a `RequestSigner` signs (the connector's
DPoP-bound tokens), shared by `source_macro_connect` and the egress proxy.

## Gotchas

- A mangled name's server segment does not identify its server: names are
  sanitized and truncated, so `macro_internal_` mangles like
  `macro_internal`. Decide anything by server with
  `RemoteMcpToolSet::server_of`, the name it was registered under.
- `unmangle` is also read by `agent_inmem`'s log replay; keep old names
  decodable.
- `dispatch_tool_call` races the call against `request_context.cancel`: the
  agent loop waits for running tools on cancel, and a server may hold a call
  (owner approval). Dropping the rmcp call sends `notifications/cancelled`.
- `TraceContext::Propagate` puts the caller's W3C context in each call's
  `_meta` (SEP-414 keys); `agent_inmem` sets it only for the harness's own
  `macro_internal`. Every other server, and every `ConnectedServer`, gets
  `Withhold`: this toolset adds nothing to its requests (egress proxy calls
  get context from the proxy's own upstream exchange).
