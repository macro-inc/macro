# time_tracking_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`time_tracking`](../AGENTS.md).

## Map

- `axum_router`: Axum router for time entries, the running timer and planned sessions, nested at `/time`.
- `report_router`: Axum router for reports over logged time, merged into the `/time` router.
- `task_close_consumer`: Releases a closed task's planned sessions, from `macro.properties`, under a consumer group of its own: a task…
- `toolset`: AI tools for logging and reading time on a task, for hosts that call tools directly (chat, channel bots, MCP).
