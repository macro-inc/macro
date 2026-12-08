# agent_egress_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`agent_egress`](../AGENTS.md).

## Map

- `github_tokens`: Minting a scoped GitHub App installation credential.
- `macro_mcp`: Answering the reserved `macro` slug with Macro's own MCP server.
- `mcp_credentials`: Resolving an owner's connected apps and custom servers, within what the session's agent was given, through the…
- `session_authority`: Resolving a sandbox's session token to the session it stands for.
- `forwarder`: Executing an already-addressed, already-stamped request.
- `tool_approvals`: Held tool calls in Postgres, and the NOTIFY that wakes their holds.
- `actor_mcp`: MCP tool exchanges with credentials isolated per invocation.
- `budgeted_mcp`: Pacing each account's MCP exchanges per upstream, with 429 retries.
