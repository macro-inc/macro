# agent_inmem_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`agent_inmem`](../AGENTS.md).

## Map

- `acp_mcp`: Dialing the HTTP MCP servers a session was handed over ACP.
- `approval_gate`: Holding Macro's own tools for the owner, through the egress approvals.
- `egress_mcp`: rmcp's streamable-HTTP client, served by the egress proxy in-process.
- `gemini_replay`: Database adapter for private Gemini replay state.
- `local_attachments`: Normalize Macro static-file images before invoking a remote model.
- `log_frames`: The production `FrameSource`: the session's durable Postgres log.
- `manager`: Provisioning for in-process agent "containers".
- `tool_catalog`: Listing a session's MCP tools for its telemetry.
