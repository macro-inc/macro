# agent_session_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`agent_session`](../AGENTS.md).

## Map

- `axum_router`: Axum router and HTTP handlers exposing the agent session service.
- `coding_agents`: Coding agent endpoints; discovery and dispatch policy live in the domain.
- `routine_sessions`: Internal-only routine session commands.
- `toolset`: Macro Internal MCP tools for agent sessions.
- `notifications`: Internal system event ingress.

## Boundaries

- Retryable reply admission stays `ReplyBusy` over HTTP (503, `Retry-After: 1`, safe body, cause in tracing); never fold it into the generic internal error.
