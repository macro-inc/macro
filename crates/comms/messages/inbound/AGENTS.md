# messages_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`messages`](../AGENTS.md).

## Map

- `axum_router`: Parent-scoped message HTTP API.
- `guest_chat`: RTC-authenticated guest access to a call's discussion.
- `toolset`: AI tools for reading and writing any entity's Discussion.
