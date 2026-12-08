# reminders_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`reminders`](../AGENTS.md).

## Map

- `axum_router`: Axum router for reminders endpoints.
- `dispatch_worker`: Queue worker driving reminder dispatch.
