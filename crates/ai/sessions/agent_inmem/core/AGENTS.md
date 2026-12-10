# agent_inmem_core

The domain: models, ports and services. No I/O. Family guide: [`agent_inmem`](../AGENTS.md).

## Map

- `admission`: Funding provider-backed turns, independent of the ACP transport.
- `agent`: The agent side of ACP, served over an in-process channel.
- `auto_model`: Which model an Auto turn runs on.
- `engine`: The seam between the ACP surface and the agentic loop that serves it.
- `experiments`: Turn-boundary experimental capabilities (`AgentExperiments`, `ExperimentResolver`, `SessionScopeGuard`).
- `gemini_replay`: Private Gemini replay state scoped to a single authorized in-memory session.
- `mcp`: The MCP servers an in-process session is handed, and how it reaches them.
- `model_access`: Plan-based model access for the in-memory runtime only.
- `model_options`: ACP session configuration generated from the turn engine catalog.
- `models`: Models this runtime advertises, including routed Fireworks and Gemini ids.
- `replay`: Rebuilding a session's model-facing conversation from its durable log.
- `session`: Per-session conversational state, held in memory.
- `session_prompt`: The memory and integrations a session's system prompt keeps while it runs.
- `skill_routing`: Which of the user's skills a turn loads on its own, and where they sit.
- `tool_gate`: Whether one of Macro's own tools may run in this turn.
- also: `tool_mode`, `tool_stream`, `turn_docs`, `user_input`
