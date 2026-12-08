# agent_preview_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`agent_preview`](../AGENTS.md).

## Map

- `control`: Authenticated Macro control routes.
- `http`: Root-mounted HTTP and WebSocket gateway.
- `ssh`: SSH listener accepting only the provisioned remote forward.
- `toolset`: Internal session-scoped MCP server.
