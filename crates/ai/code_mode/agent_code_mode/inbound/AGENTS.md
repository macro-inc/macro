# agent_code_mode_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`agent_code_mode`](../AGENTS.md).

## Map

- `axum_router`: Session-authorized reads for code execution's existing tool components.
- `reviews`: A saved review presentation is a completed tool call, never a suspended approval.
- `teammate_router`: `/teammates/me/connected-apps`: an agent teammate's own connected apps, for its scripts, which call with the t…
- `toolset`: SDK discovery and one awaited code execution exposed as ordinary tools.
