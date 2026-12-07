# mcp_toolset

An `ai_toolset::ToolSet` adapter over already-connected MCP server sessions:
lists their tools, mangles names (`mcp__<server>__<tool>`) and routes calls
back. `CombinedToolSet` joins static and MCP tools for chat and the in-process
runtime. Opening and authenticating sessions belongs to `connectors`.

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
  `_meta` (SEP-414 keys). `agent_inmem` sets it for every server: its client
  sends each call in a span parented there and takes the keys out for any
  server but `macro_internal`, so no app sees them. Every `ConnectedServer`
  gets `Withhold`: this toolset adds nothing to its requests.
