# call_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`call`](../AGENTS.md).

## Map

- `axum_router`: Axum handler and router for calls.
- `stale_call_sweeper`: Background reconciliation of active calls against their RTC rooms.
- `toolset`: AI toolset exposing call records to agents.

## Boundaries

  error mapping without giving core an HTTP dependency. Soup is an unconditional
  module; HTTP and tool adapters retain their own feature gates.
